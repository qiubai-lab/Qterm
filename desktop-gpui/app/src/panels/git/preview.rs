//! Modal side-by-side Git change preview dialog matching src/git/GitChangePreview.tsx.
use super::{Resolution, StatusTone, Workbench, present_status};
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    panels::files::editor::syntax::{self, Language},
    theme::{Theme, mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon, status_badge},
};
use gpui::{
    AnyElement, Bounds, ContentMask, Context, FontWeight, Hsla, IntoElement, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Role,
    SharedString, StyledText, canvas, div, fill, list, point, prelude::*, px, relative, rgb,
    size as gpui_size, transparent_black,
};
use qterm_runtime::tools::git::{Diff, Kind};
use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};

#[derive(Clone, Debug)]
pub struct PreviewEntry {
    pub path: String,
    pub original_path: Option<String>,
    pub status: String,
    pub staged: bool,
    pub conflict: bool,
    pub revision: Option<String>,
}

impl PreviewEntry {
    pub fn context_label(&self) -> String {
        if let Some(oid) = &self.revision {
            format!("提交 {}", oid.chars().take(7).collect::<String>())
        } else if self.conflict {
            "冲突".into()
        } else if self.staged {
            "已暂存".into()
        } else {
            "工作区".into()
        }
    }

    pub fn side_labels(&self) -> (String, String) {
        if let Some(oid) = &self.revision {
            (
                "父提交".into(),
                format!("提交 {}", oid.chars().take(7).collect::<String>()),
            )
        } else if self.conflict {
            ("当前版本".into(), "传入版本".into())
        } else if self.staged {
            ("HEAD".into(), "暂存区".into())
        } else {
            ("暂存区".into(), "工作区".into())
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SideLine {
    pub number: usize,
    pub text: String,
    pub kind: Kind,
    pub changed: Option<Range<usize>>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum AlignedRow {
    Split {
        left: Option<SideLine>,
        right: Option<SideLine>,
    },
    Info(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OverviewSegment {
    pub is_add: bool,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone)]
pub struct LoadedDiff {
    pub rows: Arc<Vec<AlignedRow>>,
    pub segments: Arc<Vec<OverviewSegment>>,
    pub language: Language,
    pub added: usize,
    pub removed: usize,
}

pub struct GitPreviewDialog {
    pub block_id: String,
    pub repository_name: String,
    pub commit_subject: Option<String>,
    pub env_title: String,
    pub entries: Vec<PreviewEntry>,
    pub selected: usize,
    pub files_expanded: bool,
    pub drawer_motion: crate::ui::transition::Transition,
    pub loading: bool,
    pub error: Option<String>,
    pub diff: Option<LoadedDiff>,
    pub scroll: ListState,
    pub request_id: u64,
}

impl GitPreviewDialog {
    pub fn current(&self) -> Option<&PreviewEntry> {
        self.entries.get(self.selected)
    }
}

fn expand_tabs(text: &str) -> String {
    if !text.contains('\t') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut col = 0usize;
    for ch in text.chars() {
        if ch == '\t' {
            let spaces = 4 - (col % 4);
            out.push_str(&"    "[..spaces]);
            col += spaces;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

fn inline_diff_ranges(old: &str, new: &str) -> (Option<Range<usize>>, Option<Range<usize>>) {
    if old == new {
        return (None, None);
    }
    let old_chars: Vec<(usize, char)> = old.char_indices().collect();
    let new_chars: Vec<(usize, char)> = new.char_indices().collect();
    let mut prefix = 0usize;
    let min_len = old_chars.len().min(new_chars.len());
    while prefix < min_len && old_chars[prefix].1 == new_chars[prefix].1 {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < min_len - prefix
        && old_chars[old_chars.len() - 1 - suffix].1 == new_chars[new_chars.len() - 1 - suffix].1
    {
        suffix += 1;
    }
    // Skip intra-line highlight when lines share no meaningful context
    if prefix == 0 && suffix == 0 {
        return (None, None);
    }
    let old_start = old_chars.get(prefix).map_or(old.len(), |(i, _)| *i);
    let old_end = old_chars
        .get(old_chars.len() - suffix)
        .map_or(old.len(), |(i, _)| *i);
    let new_start = new_chars.get(prefix).map_or(new.len(), |(i, _)| *i);
    let new_end = new_chars
        .get(new_chars.len() - suffix)
        .map_or(new.len(), |(i, _)| *i);
    (
        (old_end > old_start).then_some(old_start..old_end),
        (new_end > new_start).then_some(new_start..new_end),
    )
}

pub(super) fn align_side_by_side(diff: &Diff) -> Vec<AlignedRow> {
    let mut rows = Vec::with_capacity(diff.lines.len());
    let mut old_num = 0usize;
    let mut new_num = 0usize;
    let mut deletes: Vec<SideLine> = Vec::new();
    let mut inserts: Vec<SideLine> = Vec::new();

    let flush_hunk =
        |rows: &mut Vec<AlignedRow>, deletes: &mut Vec<SideLine>, inserts: &mut Vec<SideLine>| {
            let count = deletes.len().max(inserts.len());
            for i in 0..count {
                let mut left = deletes.get(i).cloned();
                let mut right = inserts.get(i).cloned();
                if let (Some(l), Some(r)) = (left.as_mut(), right.as_mut()) {
                    let (l_range, r_range) = inline_diff_ranges(&l.text, &r.text);
                    l.changed = l_range;
                    r.changed = r_range;
                }
                rows.push(AlignedRow::Split { left, right });
            }
            deletes.clear();
            inserts.clear();
        };

    for line in &diff.lines {
        match line.kind {
            Kind::Delete => {
                old_num += 1;
                deletes.push(SideLine {
                    number: old_num,
                    text: expand_tabs(&line.text),
                    kind: Kind::Delete,
                    changed: None,
                });
            }
            Kind::Insert => {
                new_num += 1;
                inserts.push(SideLine {
                    number: new_num,
                    text: expand_tabs(&line.text),
                    kind: Kind::Insert,
                    changed: None,
                });
            }
            Kind::Context => {
                flush_hunk(&mut rows, &mut deletes, &mut inserts);
                old_num += 1;
                new_num += 1;
                let text = expand_tabs(&line.text);
                rows.push(AlignedRow::Split {
                    left: Some(SideLine {
                        number: old_num,
                        text: text.clone(),
                        kind: Kind::Context,
                        changed: None,
                    }),
                    right: Some(SideLine {
                        number: new_num,
                        text,
                        kind: Kind::Context,
                        changed: None,
                    }),
                });
            }
            Kind::Info => {
                flush_hunk(&mut rows, &mut deletes, &mut inserts);
                rows.push(AlignedRow::Info(line.text.clone()));
            }
        }
    }
    flush_hunk(&mut rows, &mut deletes, &mut inserts);
    rows
}

fn collect_overview_segments(rows: &[AlignedRow]) -> Vec<OverviewSegment> {
    let mut segments = Vec::new();
    let mut active_del: Option<usize> = None;
    let mut active_add: Option<usize> = None;

    for (i, row) in rows.iter().enumerate() {
        let (has_del, has_add) = match row {
            AlignedRow::Split { left, right } => (
                left.as_ref().is_some_and(|l| l.kind == Kind::Delete),
                right.as_ref().is_some_and(|r| r.kind == Kind::Insert),
            ),
            AlignedRow::Info(_) => (false, false),
        };
        match (active_del, has_del) {
            (None, true) => active_del = Some(i),
            (Some(start), false) => {
                segments.push(OverviewSegment {
                    is_add: false,
                    start,
                    end: i,
                });
                active_del = None;
            }
            _ => {}
        }
        match (active_add, has_add) {
            (None, true) => active_add = Some(i),
            (Some(start), false) => {
                segments.push(OverviewSegment {
                    is_add: true,
                    start,
                    end: i,
                });
                active_add = None;
            }
            _ => {}
        }
    }
    if let Some(start) = active_del {
        segments.push(OverviewSegment {
            is_add: false,
            start,
            end: rows.len(),
        });
    }
    if let Some(start) = active_add {
        segments.push(OverviewSegment {
            is_add: true,
            start,
            end: rows.len(),
        });
    }
    segments
}

fn tone_color(tone: StatusTone, t: Theme) -> u32 {
    match tone {
        StatusTone::Modified => t.warning,
        StatusTone::Added | StatusTone::Untracked | StatusTone::Copied => t.accent,
        StatusTone::Deleted | StatusTone::Conflict => t.danger,
        StatusTone::Renamed => t.focus,
        StatusTone::Default => t.muted,
    }
}

impl Workbench {
    pub(crate) fn select_git_preview_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(preview) = dialog.git_preview_dialog.as_mut() else {
            return;
        };
        if preview.entries.is_empty() || index >= preview.entries.len() {
            return;
        }
        preview.selected = index;
        preview.files_expanded = false;
        preview.loading = true;
        preview.error = None;
        preview.diff = None;
        preview.scroll = ListState::new(0, ListAlignment::Top, px(240.));
        preview.request_id = preview.request_id.wrapping_add(1);
        let request_id = preview.request_id;
        let block_id = preview.block_id.clone();
        let entry = preview.entries[index].clone();
        cx.notify();
        self.load_git_preview_entry(block_id, entry, request_id, cx);
    }

    pub(crate) fn step_git_preview(&mut self, delta: isize, cx: &mut Context<Self>) {
        let next = self
            .dialogs
            .last()
            .and_then(|d| d.git_preview_dialog.as_ref())
            .and_then(|p| {
                if p.entries.len() < 2 {
                    None
                } else {
                    let len = p.entries.len() as isize;
                    Some(((p.selected as isize + delta).rem_euclid(len)) as usize)
                }
            });
        if let Some(index) = next {
            self.select_git_preview_entry(index, cx);
        }
    }

    pub(super) fn load_git_preview_entry(
        &mut self,
        id: String,
        entry: PreviewEntry,
        request_id: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(repository) = self.repository(&id) else {
            if let Some(preview) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.git_preview_dialog.as_mut())
                && preview.request_id == request_id
            {
                preview.loading = false;
                preview.error = Some("Git 仓库尚未加载".into());
                cx.notify();
            }
            return;
        };
        let Ok(endpoint) = self.endpoint(&id) else {
            if let Some(preview) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.git_preview_dialog.as_mut())
                && preview.request_id == request_id
            {
                preview.loading = false;
                preview.error = Some("无法连接到 Git 会话".into());
                cx.notify();
            }
            return;
        };
        let env_id = self.env.id;
        let block_id = id.clone();
        let path = entry.path.clone();
        let staged = entry.staged;
        let conflict = entry.conflict;
        let revision = entry.revision.clone();
        let task = self.host.handle.spawn(async move {
            let language = Language::detect(&path);
            let diff = if let Some(oid) = revision {
                endpoint.commit_diff(repository, oid, path).await
            } else if conflict {
                endpoint.conflict(repository, path).await
            } else {
                endpoint.change_diff(repository, path, staged).await
            }?;
            let rows = align_side_by_side(&diff);
            let segments = Arc::new(collect_overview_segments(&rows));
            Ok::<LoadedDiff, String>(LoadedDiff {
                rows: Arc::new(rows),
                segments,
                language,
                added: diff.added,
                removed: diff.removed,
            })
        });
        cx.spawn(async move |this, cx| {
            let result = match task.await {
                Ok(res) => res,
                Err(_) => Err("读取差异任务中断".into()),
            };
            let _ = this.update(cx, |v, cx| {
                if let Some(env) = v.environment(env_id)
                    && let Some(tool) = env.tools.get_mut(&block_id)
                    && let Ok(loaded) = &result
                {
                    tool.git.last_diff = Some((loaded.added, loaded.removed));
                }
                if let Some(preview) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.git_preview_dialog.as_mut())
                    && preview.request_id == request_id
                {
                    preview.loading = false;
                    match result {
                        Ok(loaded) => {
                            preview.scroll.reset(loaded.rows.len());
                            preview.diff = Some(loaded);
                            preview.error = None;
                        }
                        Err(msg) => {
                            preview.scroll.reset(0);
                            preview.diff = None;
                            preview.error = Some(msg);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn git_preview_dialog_view(
        &self,
        closing: bool,
        preview: &GitPreviewDialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let current = preview.current();
        let commit_mode = preview.commit_subject.is_some();
        let subtitle = match &preview.commit_subject {
            Some(subject) => format!("{} · {subject}", preview.repository_name),
            None => preview.repository_name.clone(),
        };
        let context_badge = current
            .map(PreviewEntry::context_label)
            .unwrap_or_else(|| "工作区".into());
        let positive_badge = commit_mode || current.is_some_and(|e| e.staged);
        let conflict_badge = current.is_some_and(|e| e.conflict);
        let (badge_dot, badge_fg, badge_bg, badge_border) = if conflict_badge {
            (t.danger, t.danger, t.danger_bg, t.danger)
        } else if positive_badge {
            (t.accent, t.accent, t.accent_bg, t.group_heading_border())
        } else {
            (t.muted, t.muted, t.raised, t.border)
        };

        // 1. Header bar
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(space::MD + 2.))
            .rounded_t(px(radius::XL - 1.))
            .bg(t.dialog_header_bg(conflict_badge))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::MD))
                            .min_w_0()
                            .child(
                                div()
                                    .typo(Type::TITLE)
                                    .text_color(rgb(t.text_strong))
                                    .child("预览 Git 更改"),
                            )
                            .when(!preview.env_title.is_empty(), |d| {
                                d.child(
                                    div()
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.muted))
                                        .child(preview.env_title.clone()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(space::MD))
                    .child(status_badge(
                        context_badge,
                        Some(badge_dot),
                        badge_fg,
                        badge_bg,
                        badge_border,
                    ))
                    .child(
                        div()
                            .id("git-preview-close")
                            .role(Role::Button)
                            .aria_label("关闭预览")
                            .hover_tip("关闭 (Esc)", t)
                            .size(px(size::CONTROL_SM))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(transparent_black())
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                            .child(icon("close", size::ICON_SM, t.muted))
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        // 2. File navigation toolbar
        let total = preview.entries.len();
        let current_num = if total > 0 { preview.selected + 1 } else { 0 };
        let can_nav = total >= 2;
        let path_text = current
            .map(|e| e.path.clone())
            .unwrap_or_else(|| "没有可预览的文件".into());
        let original_path = current.and_then(|e| e.original_path.clone());
        let status_info =
            current.map(|e| present_status(&e.status, e.conflict, e.revision.is_some()));

        let toolbar = div()
            .h(px(36.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(space::MD))
            .px(px(space::LG))
            .bg(rgb(t.raised))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .id("git-preview-files-toggle")
                    .role(Role::Button)
                    .aria_label(if preview.files_expanded {
                        "收起更改文件"
                    } else {
                        "展开更改文件"
                    })
                    .hover_tip(format!("更改文件列表 ({total})"), t)
                    .size(px(size::CONTROL_SM))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM + 1.))
                    .border_1()
                    .border_color(if preview.files_expanded {
                        rgb(t.accent).into()
                    } else {
                        transparent_black()
                    })
                    .when(preview.files_expanded, |d| d.bg(rgb(t.accent_bg)))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon(
                        "files",
                        size::ICON_SM,
                        if preview.files_expanded {
                            t.accent
                        } else {
                            t.muted
                        },
                    ))
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(p) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.git_preview_dialog.as_mut())
                        {
                            p.files_expanded = !p.files_expanded;
                            cx.notify();
                        }
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap(px(space::MD))
                    .overflow_hidden()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(mono())
                            .typo(Type::BODY_STRONG)
                            .text_color(rgb(t.text_strong))
                            .child(path_text.clone()),
                    )
                    .when_some(original_path, |d, orig| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(mono())
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.dim))
                                .child(format!("{orig} → {path_text}")),
                        )
                    }),
            )
            .when_some(preview.diff.as_ref(), |d, loaded| {
                d.child(
                    div()
                        .h(px(22.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(space::SM))
                        .font_family(mono())
                        .font_features(tabular_figures())
                        .text_size(px(12.))
                        .line_height(px(22.))
                        .child(
                            div()
                                .text_color(rgb(t.accent))
                                .child(format!("+{}", loaded.added)),
                        )
                        .child(
                            div()
                                .text_color(rgb(t.danger))
                                .child(format!("−{}", loaded.removed)),
                        ),
                )
            })
            .when_some(status_info, |d, (label, tone)| {
                d.child(
                    div()
                        .h(px(22.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(tone_color(tone, t)))
                        .child(label),
                )
            })
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .id("git-preview-prev")
                            .role(Role::Button)
                            .aria_label("上一个更改")
                            .hover_tip("上一个更改 (←)", t)
                            .size(px(size::CONTROL_SM))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::SM))
                            .border_1()
                            .border_color(transparent_black())
                            .when(!can_nav, |d| d.opacity(opacity::DISABLED))
                            .when(can_nav, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                                    .on_click(cx.listener(|v, _, _, cx| v.step_git_preview(-1, cx)))
                            })
                            .child(icon("back", size::ICON_XS, t.muted)),
                    )
                    .child(
                        div()
                            .h(px(22.))
                            .px(px(space::SM))
                            .rounded(px(radius::SM))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .typo(Type::CAPTION)
                            .child(
                                div()
                                    .text_color(rgb(t.text_strong))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(current_num.to_string()),
                            )
                            .child(div().text_color(rgb(t.dim)).child("/"))
                            .child(div().text_color(rgb(t.muted)).child(total.to_string())),
                    )
                    .child(
                        div()
                            .id("git-preview-next")
                            .role(Role::Button)
                            .aria_label("下一个更改")
                            .hover_tip("下一个更改 (→)", t)
                            .size(px(size::CONTROL_SM))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::SM))
                            .border_1()
                            .border_color(transparent_black())
                            .when(!can_nav, |d| d.opacity(opacity::DISABLED))
                            .when(can_nav, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                                    .on_click(cx.listener(|v, _, _, cx| v.step_git_preview(1, cx)))
                            })
                            .child(icon("forward", size::ICON_XS, t.muted)),
                    ),
            );

        // 3. Optional conflict bar
        let conflict_bar = current.filter(|e| e.conflict).map(|entry| {
            let id_ours = preview.block_id.clone();
            let id_theirs = preview.block_id.clone();
            let id_mark = preview.block_id.clone();
            let p_ours = entry.path.clone();
            let p_theirs = entry.path.clone();
            let p_mark = entry.path.clone();
            div()
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(space::MD))
                .px(px(space::LG))
                .py(px(space::SM))
                .bg(rgb(t.danger_bg))
                .border_b_1()
                .border_color(rgb(t.danger))
                .child(
                    div()
                        .typo(Type::LABEL)
                        .text_color(rgb(t.danger))
                        .child("合并冲突 · 选择解决策略："),
                )
                .child(
                    action_button(
                        "git-preview-ours",
                        "check",
                        "采用当前",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(24.))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.dismiss(w, cx);
                        v.resolve_conflict(
                            id_ours.clone(),
                            p_ours.clone(),
                            "采用当前版本",
                            Resolution::UseCurrent {},
                            cx,
                        );
                    })),
                )
                .child(
                    action_button(
                        "git-preview-theirs",
                        "download",
                        "采用传入",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(24.))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.dismiss(w, cx);
                        v.resolve_conflict(
                            id_theirs.clone(),
                            p_theirs.clone(),
                            "采用传入版本",
                            Resolution::UseIncoming {},
                            cx,
                        );
                    })),
                )
                .child(
                    action_button(
                        "git-preview-mark",
                        "checkCircle",
                        "标记已解决",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(24.))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.dismiss(w, cx);
                        v.resolve_conflict(
                            id_mark.clone(),
                            p_mark.clone(),
                            "标记手动合并已完成",
                            Resolution::MarkResolved {},
                            cx,
                        );
                    })),
                )
        });

        // 4. Main side-by-side diff stage
        let (before_label, after_label) = current
            .map(PreviewEntry::side_labels)
            .unwrap_or_else(|| ("变更前".into(), "变更后".into()));

        let source_headings = div()
            .h(px(28.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(rgb(t.surface))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(space::LG))
                    .typo(Type::LABEL)
                    .text_color(rgb(t.muted))
                    .child(before_label),
            )
            .child(div().w(px(1.)).h_full().flex_shrink_0().bg(rgb(t.subtle)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(space::LG))
                    .typo(Type::LABEL)
                    .text_color(rgb(t.muted))
                    .child(after_label),
            )
            .child(
                div()
                    .w(px(15.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(rgb(t.surface))
                    .border_l_1()
                    .border_color(rgb(t.subtle)),
            );

        let font_px = self.env.settings.appearance.git_font_size.pixels() as f32;
        let row_h = (font_px + 9.).max(20.);
        let diff_body: AnyElement = if preview.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .typo(Type::BODY)
                .text_color(rgb(t.dim))
                .child("正在读取差异…")
                .into_any_element()
        } else if let Some(err) = &preview.error {
            let retry_idx = preview.selected;
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(space::MD))
                .p(px(space::XL))
                .child(
                    div()
                        .typo(Type::BODY_STRONG)
                        .text_color(rgb(t.danger))
                        .child("无法读取更改"),
                )
                .child(
                    div()
                        .typo(Type::BODY_SM)
                        .text_color(rgb(t.muted))
                        .child(err.clone()),
                )
                .child(
                    action_button(
                        "git-preview-retry",
                        "refresh",
                        "重试",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.select_git_preview_entry(retry_idx, cx);
                    })),
                )
                .into_any_element()
        } else if let Some(loaded) = &preview.diff {
            if loaded.rows.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .typo(Type::BODY_SM)
                    .text_color(rgb(t.dim))
                    .child("没有可显示的文本差异")
                    .into_any_element()
            } else {
                let rows = loaded.rows.clone();
                let segments = loaded.segments.clone();
                let language = loaded.language;
                let count = rows.len();
                let metrics = DiffMetrics {
                    row_h,
                    font_px,
                    gutter_w: diff_gutter_width(count, font_px),
                };
                let row_scroll = preview.scroll.clone();
                let diff_list = list(preview.scroll.clone(), move |i, _, _| {
                    render_aligned_row(&rows, i, metrics, language, t, &row_scroll)
                })
                .flex_1()
                .min_h_0()
                .bg(rgb(t.canvas));

                let ruler = render_overview_ruler(&preview.scroll, segments, count, row_h, t, cx);

                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_stretch()
                    .child(diff_list)
                    .child(ruler)
                    .into_any_element()
            }
        } else {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .typo(Type::BODY_SM)
                .text_color(rgb(t.dim))
                .child("没有可显示的差异")
                .into_any_element()
        };

        // 5. Floating file switcher drawer (overlaid on top-left of stage)
        let file_drawer = preview
            .drawer_motion
            .frame(
                preview.files_expanded,
                crate::ui::transition::DRAWER,
                cx.reduce_motion(),
            )
            .map(|frame| {
                let mut list = div()
                    .id("git-preview-file-drawer-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .p(px(space::XS))
                    .gap(px(2.));
                for (idx, entry) in preview.entries.iter().enumerate() {
                    let active = idx == preview.selected;
                    let (status_label, tone) =
                        present_status(&entry.status, entry.conflict, entry.revision.is_some());
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("git-preview-file-item-{idx}")))
                            .role(Role::MenuItem)
                            .h(px(28.))
                            .flex_shrink_0()
                            .px(px(space::MD))
                            .rounded(px(radius::SM))
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .cursor_pointer()
                            .bg(if active {
                                t.active_row_bg()
                            } else {
                                transparent_black().into()
                            })
                            .border_1()
                            .border_color(if active {
                                rgb(t.selection_marker).into()
                            } else {
                                transparent_black()
                            })
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(icon(
                                if entry.conflict {
                                    "mergeConflict"
                                } else {
                                    "file"
                                },
                                size::ICON_XS,
                                if active { t.selection_marker } else { t.accent },
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(mono())
                                    .typo(Type::BODY_SM)
                                    .text_color(rgb(if active { t.text_strong } else { t.text }))
                                    .child(entry.path.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child(entry.context_label()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .typo(Type::MICRO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(tone_color(tone, t)))
                                    .child(status_label),
                            )
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.select_git_preview_entry(idx, cx);
                            })),
                    );
                }
                frame.apply(
                    div()
                        .absolute()
                        .top(px(6.))
                        .left(px(6. - frame.offset))
                        .w(px(340.))
                        .max_h(relative(0.84))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(radius::LG))
                        .bg(t.floating_bg())
                        .border_1()
                        .border_color(t.floating_border())
                        .shadow(t.floating_shadow())
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .h(px(28.))
                                .flex_shrink_0()
                                .px(px(space::MD))
                                .flex()
                                .items_center()
                                .justify_between()
                                .border_b_1()
                                .border_color(rgb(t.subtle))
                                .typo(Type::LABEL)
                                .text_color(rgb(t.muted))
                                .child("更改文件")
                                .child(
                                    div()
                                        .font_family(mono())
                                        .font_features(tabular_figures())
                                        .typo(Type::MICRO)
                                        .text_color(rgb(t.dim))
                                        .child(total.to_string()),
                                ),
                        )
                        .child(list),
                )
            });

        let stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(source_headings)
            .child(diff_body)
            .when_some(file_drawer, |d, drawer| d.child(drawer));

        let card = div()
            .id("git-preview-dialog-card")
            .role(Role::Dialog)
            .aria_label("预览 Git 更改")
            .w(relative(0.92))
            .max_w(px(1280.))
            .h(relative(0.86))
            .max_h(px(840.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(toolbar)
            .when_some(conflict_bar, |d, bar| d.child(bar))
            .child(stage);

        div()
            .id("git-preview-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .when(!closing, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                )
            })
            .child(card)
            .into_any_element()
    }
}

fn render_overview_ruler(
    scroll: &ListState,
    segments: Arc<Vec<OverviewSegment>>,
    total_rows: usize,
    row_h: f32,
    t: Theme,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let track_bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));
    let paint_bounds = track_bounds.clone();
    let paint_scroll = scroll.clone();
    let paint_segments = segments.clone();
    let change_count = segments.len();

    let ruler_canvas = canvas(
        move |bounds, _, _| {
            *paint_bounds.borrow_mut() = Some(bounds);
        },
        move |bounds, _, window, _| {
            let track_top = f32::from(bounds.origin.y) + 2.;
            let track_h = (f32::from(bounds.size.height) - 4.).max(1.);
            let track_left = f32::from(bounds.origin.x);
            let track_w = f32::from(bounds.size.width);

            // Viewport thumb computed in the same row-index coordinate space as diff markers
            let (thumb_top, thumb_h) = if total_rows == 0 {
                (track_top, track_h)
            } else {
                let total_f = total_rows as f32;
                let logical_top = paint_scroll.logical_scroll_top();
                let first_row = logical_top.item_ix.min(total_rows.saturating_sub(1));
                let vp = paint_scroll.viewport_bounds();
                let vp_h = f32::from(vp.size.height).max(row_h);
                let vp_bottom = vp.origin.y + vp.size.height;
                let mut visible_end = first_row;
                let mut measured_any = false;
                while visible_end < total_rows {
                    let Some(item_bounds) = paint_scroll.bounds_for_item(visible_end) else {
                        break;
                    };
                    measured_any = true;
                    if item_bounds.origin.y >= vp_bottom {
                        break;
                    }
                    visible_end += 1;
                }
                let start_frac = (first_row as f32 / total_f).clamp(0., 1.);
                let end_frac = if measured_any && visible_end > first_row {
                    (visible_end as f32 / total_f).clamp(start_frac, 1.)
                } else {
                    ((first_row as f32 + (vp_h / row_h.max(1.))) / total_f).clamp(start_frac, 1.)
                };
                let raw_h = ((end_frac - start_frac) * track_h).clamp(20., track_h);
                let raw_top = (track_top + start_frac * track_h)
                    .min(track_top + track_h - raw_h)
                    .max(track_top);
                (raw_top, raw_h)
            };
            let thumb_rect = Bounds::new(
                point(px(track_left + 1.), px(thumb_top)),
                gpui_size(px((track_w - 2.).max(4.)), px(thumb_h)),
            );
            window.paint_quad(
                fill(thumb_rect, rgb(t.accent_bg))
                    .corner_radii(gpui::Corners::all(px(5.)))
                    .border_widths(gpui::Edges::all(px(1.)))
                    .border_color(rgb(t.group_heading_border())),
            );

            // Two-column diff markers: deletions on left (red), additions on right (accent)
            if total_rows > 0 {
                let total_f = total_rows as f32;
                let mut merged: Vec<(bool, f32, f32)> = Vec::new();
                for seg in paint_segments.iter() {
                    let top = track_top + (seg.start as f32 / total_f) * track_h;
                    let bot = track_top + (seg.end as f32 / total_f) * track_h;
                    let h = (bot - top).max(3.);
                    if let Some(last) = merged.last_mut()
                        && last.0 == seg.is_add
                        && top <= last.1 + last.2 + 1.
                    {
                        last.2 = last.2.max(top + h - last.1);
                    } else {
                        merged.push((seg.is_add, top, h));
                    }
                }
                for (is_add, top, h) in merged {
                    let col = if is_add { t.accent } else { t.danger };
                    let x = if is_add {
                        track_left + (track_w * 0.5) + 1.
                    } else {
                        track_left + 2.5
                    };
                    let marker_w = (track_w * 0.5 - 3.5).max(3.);
                    let clamped_h = h.min((track_top + track_h - top).max(2.));
                    let rect = Bounds::new(
                        point(px(x), px(top)),
                        gpui_size(px(marker_w), px(clamped_h)),
                    );
                    window
                        .paint_quad(fill(rect, rgb(col)).corner_radii(gpui::Corners::all(px(1.5))));
                }
            }
        },
    )
    .size_full();

    let jump = move |pointer_y: Pixels,
                     bounds_ref: &Rc<RefCell<Option<Bounds<Pixels>>>>,
                     v: &mut Workbench,
                     cx: &mut Context<Workbench>| {
        let Some(bounds) = *bounds_ref.borrow() else {
            return;
        };
        let track_h = f32::from(bounds.size.height).max(1.);
        let ratio = ((f32::from(pointer_y) - f32::from(bounds.origin.y)) / track_h).clamp(0., 1.);
        if let Some(preview) = v
            .dialogs
            .last_mut()
            .and_then(|d| d.git_preview_dialog.as_mut())
            && total_rows > 0
        {
            let target = ((ratio * total_rows as f32).floor() as usize).min(total_rows - 1);
            preview.scroll.scroll_to(ListOffset {
                item_ix: target,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    };

    let down_bounds = track_bounds.clone();
    let move_bounds = track_bounds;
    let hint = if change_count > 0 {
        format!("快速定位差异 · 共 {change_count} 处变更（点击或拖动跳转）")
    } else {
        "快速定位（点击或拖动滚动）".into()
    };

    div()
        .id("git-preview-overview-ruler")
        .hover_tip(hint, t)
        .w(px(15.))
        .h_full()
        .flex_shrink_0()
        .bg(rgb(t.surface))
        .border_l_1()
        .border_color(rgb(t.subtle))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                jump(e.position.y, &down_bounds, v, cx);
            }),
        )
        .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
            if e.pressed_button == Some(MouseButton::Left) {
                jump(e.position.y, &move_bounds, v, cx);
            }
        }))
        .child(ruler_canvas)
        .into_any_element()
}

fn is_spacer_at(rows: &[AlignedRow], index: usize, is_left: bool) -> bool {
    match rows.get(index) {
        Some(AlignedRow::Split { left, right }) => {
            if is_left {
                left.is_none()
            } else {
                right.is_none()
            }
        }
        _ => false,
    }
}

fn diff_gutter_width(row_count: usize, font_px: f32) -> f32 {
    let digits = row_count.max(1).ilog10() as usize + 1;
    (digits.max(2) as f32 * (font_px * 0.6).max(6.5) + 14.)
        .round()
        .clamp(30., 56.)
}

#[derive(Clone, Copy)]
struct DiffMetrics {
    row_h: f32,
    font_px: f32,
    gutter_w: f32,
}

fn render_aligned_row(
    rows: &[AlignedRow],
    index: usize,
    metrics: DiffMetrics,
    language: Language,
    t: Theme,
    scroll: &ListState,
) -> AnyElement {
    let DiffMetrics { row_h, font_px, .. } = metrics;
    match &rows[index] {
        AlignedRow::Info(text) => div()
            .w_full()
            .min_h(px(row_h))
            .px(px(space::LG))
            .py(px(2.))
            .flex()
            .items_center()
            .bg(rgb(t.raised))
            .font_family(mono())
            .text_size(px(font_px))
            .line_height(px(row_h))
            .text_color(rgb(t.muted))
            .child(text.clone())
            .into_any_element(),
        AlignedRow::Split { left, right } => {
            let left_top_edge = index == 0 || !is_spacer_at(rows, index - 1, true);
            let left_bot_edge = !is_spacer_at(rows, index + 1, true);
            let right_top_edge = index == 0 || !is_spacer_at(rows, index - 1, false);
            let right_bot_edge = !is_spacer_at(rows, index + 1, false);
            div()
                .w_full()
                .min_h(px(row_h))
                .flex()
                .items_stretch()
                .font_family(mono())
                .text_size(px(font_px))
                .line_height(px(row_h))
                .child(render_side_cell(
                    left.as_ref(),
                    metrics,
                    language,
                    t,
                    scroll,
                    left_top_edge,
                    left_bot_edge,
                ))
                .child(div().w(px(1.)).flex_shrink_0().bg(rgb(t.subtle)))
                .child(render_side_cell(
                    right.as_ref(),
                    metrics,
                    language,
                    t,
                    scroll,
                    right_top_edge,
                    right_bot_edge,
                ))
                .into_any_element()
        }
    }
}

fn render_spacer_hatch(t: Theme, scroll: ListState) -> AnyElement {
    let mut stripe: Hsla = rgb(t.muted).into();
    stripe.a = if t.canvas > 0x808080 { 0.13 } else { 0.10 };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let left = f32::from(bounds.origin.x);
            let top = f32::from(bounds.origin.y);
            let right = left + f32::from(bounds.size.width);
            let bottom = top + f32::from(bounds.size.height);
            if right <= left || bottom <= top {
                return;
            }
            const PERIOD: f32 = 12.0;
            let scroll_y = f32::from(scroll.scroll_px_offset_for_scrollbar().y);
            let c_min = left + (top - scroll_y);
            let c_max = right + (bottom - scroll_y);
            let k_start = (c_min / PERIOD).floor() as i32 - 1;
            let k_end = (c_max / PERIOD).ceil() as i32 + 1;
            let mut builder = PathBuilder::stroke(px(4.));
            for k in k_start..=k_end {
                let c = k as f32 * PERIOD + scroll_y;
                let y0 = bottom + 4.;
                let x0 = c - y0;
                let y1 = top - 4.;
                let x1 = c - y1;
                builder.move_to(point(px(x0), px(y0)));
                builder.line_to(point(px(x1), px(y1)));
            }
            if let Ok(path) = builder.build() {
                window.with_content_mask(Some(ContentMask { bounds }), |w| {
                    w.paint_path(path, stripe);
                });
            }
        },
    )
    .size_full()
    .into_any_element()
}

fn render_side_cell(
    cell: Option<&SideLine>,
    metrics: DiffMetrics,
    language: Language,
    t: Theme,
    scroll: &ListState,
    top_edge: bool,
    bot_edge: bool,
) -> AnyElement {
    let DiffMetrics {
        row_h, gutter_w, ..
    } = metrics;
    let Some(line) = cell else {
        return div()
            .flex_1()
            .min_w_0()
            .min_h(px(row_h))
            .flex()
            .items_stretch()
            .bg(rgb(t.canvas))
            .child(
                div()
                    .w(px(gutter_w + 2.))
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(rgb(t.subtle)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(top_edge, |d| d.border_t_1().border_color(rgb(t.subtle)))
                    .when(bot_edge, |d| d.border_b_1().border_color(rgb(t.subtle)))
                    .child(render_spacer_hatch(t, scroll.clone())),
            )
            .into_any_element();
    };
    let (bg, strip, fg) = match line.kind {
        Kind::Delete => (t.danger_bg, Some(t.danger), t.text),
        Kind::Insert => (t.accent_bg, Some(t.accent), t.text),
        Kind::Context => (t.canvas, None, t.foreground),
        Kind::Info => (t.raised, None, t.muted),
    };
    let mut runs = syntax::runs(language, &line.text, t);
    if let Some(range) = &line.changed {
        let mut hl: Hsla = match line.kind {
            Kind::Delete => rgb(t.danger).into(),
            Kind::Insert => rgb(t.accent).into(),
            _ => rgb(t.selection).into(),
        };
        hl.a = if t.canvas > 0x808080 { 0.22 } else { 0.26 };
        runs = syntax::apply_run_background(runs, range.clone(), hl);
    }
    let code = StyledText::new(line.text.clone()).with_runs(runs);
    div()
        .flex_1()
        .min_w_0()
        .min_h(px(row_h))
        .flex()
        .items_stretch()
        .bg(rgb(bg))
        .child(
            div()
                .w(px(2.))
                .flex_shrink_0()
                .when_some(strip, |d, color| d.bg(rgb(color))),
        )
        .child(
            div()
                .w(px(gutter_w))
                .pr(px(space::SM))
                .flex_shrink_0()
                .text_right()
                .font_features(tabular_figures())
                .text_color(rgb(t.dim))
                .child(line.number.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr(px(space::MD))
                .text_color(rgb(fg))
                .child(code),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use qterm_runtime::tools::git::Line;

    #[test]
    fn side_by_side_alignment_pairs_hunks_and_inserts_spacers() {
        let diff = Diff {
            lines: vec![
                Line {
                    kind: Kind::Context,
                    number: 1,
                    text: "a".into(),
                },
                Line {
                    kind: Kind::Delete,
                    number: 2,
                    text: "old1".into(),
                },
                Line {
                    kind: Kind::Insert,
                    number: 2,
                    text: "new1".into(),
                },
                Line {
                    kind: Kind::Insert,
                    number: 3,
                    text: "new2".into(),
                },
                Line {
                    kind: Kind::Context,
                    number: 4,
                    text: "b".into(),
                },
            ],
            added: 2,
            removed: 1,
        };
        let rows = align_side_by_side(&diff);
        assert_eq!(rows.len(), 4);
        assert!(matches!(
            &rows[0],
            AlignedRow::Split {
                left: Some(l),
                right: Some(r)
            } if l.number == 1 && r.number == 1
        ));
        assert!(matches!(
            &rows[1],
            AlignedRow::Split {
                left: Some(l),
                right: Some(r)
            } if l.text == "old1" && r.text == "new1"
        ));
        assert!(matches!(
            &rows[2],
            AlignedRow::Split {
                left: None,
                right: Some(r)
            } if r.text == "new2" && r.number == 3
        ));
        assert!(matches!(
            &rows[3],
            AlignedRow::Split {
                left: Some(l),
                right: Some(r)
            } if l.number == 3 && r.number == 4
        ));
    }

    #[test]
    fn inline_diff_highlights_only_changed_utf8_span() {
        let (old_r, new_r) = inline_diff_ranges("let 名称 = old_val;", "let 名称 = new_value;");
        assert_eq!(old_r.map(|r| &"let 名称 = old_val;"[r]), Some("old_val"));
        assert_eq!(
            new_r.map(|r| &"let 名称 = new_value;"[r]),
            Some("new_value")
        );
        assert_eq!(inline_diff_ranges("same", "same"), (None, None));
        assert_eq!(inline_diff_ranges("abc", "xyz"), (None, None));
    }
}
