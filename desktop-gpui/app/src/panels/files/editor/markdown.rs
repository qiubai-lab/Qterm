//! Bounded native Markdown preview. Never load embedded media or interpret HTML.
//! Pathological documents fall back to the virtual, read-only source viewer.
use super::{Buffer, Workbench};
use crate::{
    dialogs::Dialog,
    theme::{Theme, mono},
};
use gpui::{prelude::*, *};
use std::{ops::Range, rc::Rc};

pub(super) struct Document {
    pub text: Buffer,
    pub scroll: ListState,
    blocks: Rc<Vec<Block>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Body,
    Heading(u8),
    Code,
    Quote,
    Rule,
    Header,
    Cells,
}
enum Mark {
    Strong,
    Italic,
    Code,
    Link(String),
    Muted,
}
struct Cell {
    value: String,
    marks: Vec<(Range<usize>, Mark)>,
}
struct Block {
    kind: Kind,
    cells: Vec<Cell>,
    start: usize,
}

fn inline(mut raw: &str) -> Cell {
    let mut value = String::new();
    let mut marks = vec![];
    let mut chunks = 0;
    while !raw.is_empty() {
        chunks += 1;
        let start = value.len();
        if chunks > 512 || marks.len() >= 128 {
            value.push_str(raw);
            break;
        }
        let image = raw.starts_with("![");
        if let Some(rest) = raw.strip_prefix(if image { "![" } else { "[" })
            && let Some((label, rest)) = rest.split_once("](")
            && let Some((url, tail)) = rest.split_once(')')
        {
            let style = if image {
                value.push_str(&format!("[图片已禁用 · {label}]"));
                Mark::Muted
            } else {
                value.push_str(label);
                qterm_terminal::http_link(url).map_or(Mark::Muted, Mark::Link)
            };
            if value.len() > start {
                marks.push((start..value.len(), style));
            }
            raw = tail;
            continue;
        }
        let delimiter = if raw.starts_with("**") {
            "**"
        } else if raw.starts_with("__") {
            "__"
        } else if raw.starts_with('`') {
            "`"
        } else {
            "*"
        };
        if let Some(rest) = raw.strip_prefix(delimiter)
            && let Some((text, tail)) = rest.split_once(delimiter)
            && !text.is_empty()
        {
            value.push_str(text);
            marks.push((
                start..value.len(),
                match delimiter {
                    "`" => Mark::Code,
                    "*" => Mark::Italic,
                    _ => Mark::Strong,
                },
            ));
            raw = tail;
            continue;
        }
        let n = raw
            .char_indices()
            .skip(1)
            .find(|(_, c)| matches!(c, '[' | '!' | '*' | '_' | '`'))
            .map_or(raw.len(), |(n, _)| n);
        value.push_str(&raw[..n]);
        raw = &raw[n..];
    }
    Cell { value, marks }
}

fn columns(s: &str) -> impl Iterator<Item = &str> {
    s.trim().trim_matches('|').split('|').map(str::trim)
}

fn separator(s: &str) -> bool {
    s.contains('|')
        && columns(s).all(|cell| {
            let dashes = cell.trim_matches(':');
            dashes.len() >= 3 && dashes.bytes().all(|c| c == b'-')
        })
}

fn parse(source: &str) -> Option<(Vec<Block>, String)> {
    let mut blocks = vec![];
    let mut text = String::new();
    let mut fence = None;
    let mut table = false;
    let mut count = 0;
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        if line.len() > 8192 || blocks.len() >= 20_000 {
            return None;
        }
        let trimmed = line.trim_start();
        let mut body = trimmed;
        let mut bullet = None;
        let kind = if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
                continue;
            }
            body = line;
            Kind::Code
        } else if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = Some(&trimmed[..3]);
            table = false;
            continue;
        } else if trimmed.contains('|') && lines.peek().is_some_and(|next| separator(next)) {
            lines.next();
            table = true;
            Kind::Header
        } else if table && trimmed.contains('|') {
            Kind::Cells
        } else {
            table = false;
            let level = trimmed.bytes().take_while(|&c| c == b'#').count();
            if (1..=6).contains(&level) && trimmed[level..].starts_with(' ') {
                body = trimmed[level..].trim_start();
                Kind::Heading(level as u8)
            } else if let Some(quote) = trimmed.strip_prefix('>') {
                body = quote.trim_start();
                Kind::Quote
            } else if matches!(trimmed, "---" | "***" | "___") {
                body = "";
                Kind::Rule
            } else {
                for (prefix, symbol) in [
                    ("- [x] ", "☑  "),
                    ("- [X] ", "☑  "),
                    ("- [ ] ", "☐  "),
                    ("- ", "•  "),
                    ("* ", "•  "),
                    ("+ ", "•  "),
                ] {
                    if let Some(rest) = trimmed.strip_prefix(prefix) {
                        body = rest;
                        bullet = Some(symbol);
                        break;
                    }
                }
                Kind::Body
            }
        };
        let cells = match kind {
            Kind::Code => vec![Cell {
                value: body.into(),
                marks: vec![],
            }],
            Kind::Header | Kind::Cells => columns(body).map(inline).collect(),
            _ => vec![inline(&format!("{}{body}", bullet.unwrap_or("")))],
        };
        count += cells.iter().map(|c| 1 + c.marks.len()).sum::<usize>();
        if cells.len() > 64 || count > 60_000 {
            return None;
        }
        if !blocks.is_empty() {
            text.push('\n');
        }
        let start = text.len();
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                text.push('\t');
            }
            text.push_str(&cell.value);
        }
        blocks.push(Block { kind, cells, start });
    }
    if blocks.is_empty() {
        return None;
    }
    Some((blocks, text))
}

impl Document {
    pub fn parse(source: &str) -> Option<Self> {
        let (blocks, text) = parse(source)?;
        Some(Self {
            text: Buffer::new(text),
            scroll: ListState::new(blocks.len(), ListAlignment::Top, px(160.))
                .with_uniform_item_height(px(crate::design::size::ROW)),
            blocks: Rc::new(blocks),
        })
    }
    pub fn render(
        &self,
        id: &str,
        file: uuid::Uuid,
        t: Theme,
        size: f32,
        cx: &mut Context<Workbench>,
    ) -> AnyElement {
        let blocks = self.blocks.clone();
        let selected = self.text.range();
        let key = id.to_owned();
        let owner = cx.weak_entity();
        list(self.scroll.clone(), move |i, _, _| {
            let block = &blocks[i];
            let mut start = block.start;
            let table = matches!(block.kind, Kind::Header | Kind::Cells);
            let mut row = div()
                .w_full()
                .px_4()
                .text_size(px(size))
                .line_height(px(size + 8.))
                .text_color(rgb(t.text));
            row = match block.kind {
                Kind::Heading(level) => {
                    let n = size
                        + match level {
                            1 => 10.,
                            2 => 6.,
                            _ => 3.,
                        };
                    row.pt_3()
                        .pb_1()
                        .text_size(px(n))
                        .line_height(px(n + 8.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(t.text_strong))
                }
                Kind::Code => row
                    .bg(rgb(t.raised))
                    .font_family(mono())
                    .text_size(px(size - 1.)),
                Kind::Quote => row
                    .border_l_2()
                    .border_color(rgb(t.accent))
                    .bg(rgb(t.accent_bg))
                    .text_color(rgb(t.muted)),
                Kind::Rule => row.my_2().border_t_1().border_color(rgb(t.border)),
                Kind::Header | Kind::Cells => row.flex().when(block.kind == Kind::Header, |d| {
                    d.font_weight(FontWeight::BOLD).bg(rgb(t.raised))
                }),
                Kind::Body => row.min_h(px(size)),
            };
            for (j, cell) in block.cells.iter().enumerate() {
                let mut links = vec![];
                let mut ranges = vec![];
                let mut styles = vec![];
                let active = selected.start.saturating_sub(start).min(cell.value.len())
                    ..selected.end.saturating_sub(start).min(cell.value.len());
                for (range, mark) in &cell.marks {
                    let mut style = HighlightStyle::default();
                    match mark {
                        Mark::Strong => style.font_weight = Some(FontWeight::BOLD),
                        Mark::Italic => style.font_style = Some(FontStyle::Italic),
                        Mark::Code => style.background_color = Some(rgb(t.raised).into()),
                        Mark::Muted => style.color = Some(rgb(t.muted).into()),
                        Mark::Link(url) => {
                            style.color = Some(rgb(t.accent).into());
                            links.push(url.clone());
                            ranges.push(range.clone());
                        }
                    }
                    if active.is_empty() || range.end <= active.start || range.start >= active.end {
                        styles.push((range.clone(), style));
                    }
                }
                if !active.is_empty() {
                    styles.push((
                        active,
                        HighlightStyle {
                            background_color: Some(rgb(t.selection).into()),
                            ..Default::default()
                        },
                    ));
                    styles.sort_by_key(|(range, _)| range.start);
                }
                let label = StyledText::new(cell.value.clone()).with_highlights(styles);
                let press = owner.clone();
                let drag = owner.clone();
                let layout = label.layout().clone();
                let origin = layout.clone();
                let key = key.clone();
                let owner = owner.clone();
                let label = InteractiveText::new(("markdown", i * 64 + j), label).on_click(
                    ranges,
                    move |index, _, cx| {
                        let url = links[index].clone();
                        let _ = owner.update(cx, |v, cx| {
                            v.show(
                                Dialog::new("在系统浏览器中打开链接？")
                                    .description(url.clone())
                                    .action("close", "取消", |_, _, _, _| {})
                                    .action("externalLink", "打开链接", move |_, _, _, cx| {
                                        cx.open_url(&url)
                                    }),
                                cx,
                            );
                        });
                    },
                );
                row = row.child(
                    div()
                        .cursor_text()
                        .on_mouse_down(MouseButton::Left, move |e, _, cx| {
                            let at = start
                                + origin
                                    .index_for_position(e.position)
                                    .unwrap_or_else(|at| at);
                            let _ = press.update(cx, |v, cx| {
                                v.change(crate::workspace::model::Action::Focus(key.clone()), cx);
                                v.marked.abandon();
                                if let Some(state) = v.env.tools.get_mut(&key)
                                    && let Some(editor) =
                                        state.files.editor.as_mut().filter(|d| d.id == file)
                                {
                                    state.files.input = None;
                                    editor.displayed_text().point(
                                        at,
                                        e.modifiers.shift,
                                        e.click_count,
                                    );
                                    v.editor_selection = (e.click_count == 1).then_some(file);
                                    cx.notify();
                                }
                            });
                        })
                        .on_mouse_move(move |e, _, cx| {
                            if e.pressed_button != Some(MouseButton::Left) {
                                return;
                            }
                            let at = start
                                + layout
                                    .index_for_position(e.position)
                                    .unwrap_or_else(|at| at);
                            let _ = drag.update(cx, |v, cx| {
                                if v.editor_selection == Some(file)
                                    && let Some(editor) = v.editor_mut().filter(|d| d.id == file)
                                {
                                    let b = editor.displayed_text();
                                    if b.cursor != at {
                                        b.set(at, true);
                                        cx.notify();
                                    }
                                }
                            });
                        })
                        .when(table, |d| {
                            d.flex_1()
                                .min_w_0()
                                .border_1()
                                .border_color(rgb(t.subtle))
                                .px_2()
                                .py_1()
                        })
                        .child(label),
                );
                start += cell.value.len() + 1;
            }
            row.into_any_element()
        })
        .flex_1()
        .min_h_0()
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Mark, inline, parse};
    #[test]
    fn preview_search_uses_visible_text_and_preserves_code() {
        let (blocks, text) =
            parse("# 中文 **标题**\n- [x] 任务\n```rs\n**code**\n```\n|a|b|\n|---|:---:|\n|1|2|")
                .unwrap();
        assert_eq!(text, "中文 标题\n☑  任务\n**code**\na\tb\n1\t2");
        assert_eq!(blocks[0].kind, Kind::Heading(1));
        assert_eq!(blocks[2].kind, Kind::Code);
        assert_eq!(blocks[3].kind, Kind::Header);
        assert_eq!(blocks[4].kind, Kind::Cells);
    }
    #[test]
    fn links_are_validated_and_media_never_becomes_a_link() {
        let cell = inline(
            "[本地](file:///tmp/test) [网站](https://example.org) ![x](https://example.org/test.png)",
        );
        assert!(matches!(cell.marks[0].1, Mark::Muted));
        assert!(matches!(cell.marks[1].1, Mark::Link(_)));
        assert!(matches!(cell.marks[2].1, Mark::Muted));
        assert!(!cell.value.contains("https://"));
        assert!(parse(&"a".repeat(8193)).is_none());
    }
}
