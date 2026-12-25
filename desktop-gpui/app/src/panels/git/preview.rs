use super::{Preview, Resolution, Workbench};
use crate::ui::{ButtonTone, action_button, badge, tool};
use gpui::{
    AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba, uniform_list,
};
use qterm_runtime::tools::git::Kind;

impl Workbench {
    pub(super) fn git_preview(&self, id: &str, p: &Preview, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        let diff = p.diff.clone();
        let count = diff.lines.len();
        let row_height = px(self.env.settings.appearance.git_font_size.pixels() as f32 + 10.);
        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .h(px(33.))
            .flex_shrink_0()
            .border_y_1()
            .border_color(rgb(t.border))
            .child(
                tool(format!("git-return-{id}"), "back", "", t, false).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if let Some(t) = v.env.tools.get_mut(&key) {
                            t.git.preview = None;
                            cx.notify()
                        }
                    },
                )),
            )
            .child(badge(
                if let Some(oid) = &p.revision {
                    oid.chars().take(7).collect::<String>()
                } else if p.conflict {
                    "冲突".into()
                } else if p.staged {
                    "暂存区".into()
                } else {
                    "工作区".into()
                },
                t.muted,
                t.raised,
                t.subtle,
            ))
            .child(div().flex_1().min_w_0().truncate().child(p.path.clone()))
            .child(
                div()
                    .text_color(rgb(t.accent))
                    .child(format!("+{}", diff.added)),
            )
            .child(
                div()
                    .text_color(rgb(t.danger))
                    .child(format!("−{}", diff.removed)),
            );
        if p.conflict {
            let key = id.to_owned();
            let path = p.path.clone();
            head = head.child(
                tool(
                    format!("resolve-{id}"),
                    "mergeConflict",
                    "解决冲突",
                    t,
                    true,
                )
                .on_click(
                    cx.listener(move |v, _, _, cx| v.resolve_menu(key.clone(), path.clone(), cx)),
                ),
            );
        }
        if count == 0 {
            return div()
                .child(head)
                .child(
                    div()
                        .p_4()
                        .text_color(rgb(t.muted))
                        .child("没有可显示的文本差异"),
                )
                .into_any_element();
        }
        let widest = p.widest;
        let numbers = p.numbers.clone();
        let list = uniform_list(
            SharedString::from(format!("git-diff-{id}-{}-{}", p.path, p.staged)),
            count,
            move |rows, _, _| {
                rows.map(|i| {
                    let line = &diff.lines[i];
                    let (prefix, color) = match line.kind {
                        Kind::Context => (" ", t.foreground),
                        Kind::Insert => ("+", t.ansi[2]),
                        Kind::Delete => ("-", t.ansi[1]),
                        Kind::Info => ("·", t.muted),
                    };
                    let (old, new) = numbers[i];
                    let gutter = |number: usize| {
                        div()
                            .w(px(42.))
                            .flex_shrink_0()
                            .text_right()
                            .text_color(rgb(t.dim))
                            .child(if number == 0 {
                                String::new()
                            } else {
                                number.to_string()
                            })
                    };
                    div()
                        .h(row_height)
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(crate::theme::mono())
                        .bg(rgb(t.canvas))
                        .text_color(rgb(color))
                        .when(matches!(line.kind, Kind::Insert | Kind::Delete), |d| {
                            d.bg(rgba(color << 8 | 22))
                        })
                        .child(gutter(old))
                        .child(gutter(new))
                        .child(prefix)
                        .child(
                            div()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .child(line.text.clone()),
                        )
                })
                .collect()
            },
        )
        .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(widest)
        .flex_1()
        .min_h_0();
        let mut container = div().flex().flex_col().min_h_0().flex_1().child(head);
        if p.conflict {
            let id_ours = id.to_owned();
            let id_theirs = id.to_owned();
            let id_mark = id.to_owned();
            let p_ours = p.path.clone();
            let p_theirs = p.path.clone();
            let p_mark = p.path.clone();
            container = container.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(6.))
                    .flex_shrink_0()
                    .bg(rgb(t.danger_bg))
                    .border_b_1()
                    .border_color(rgb(t.danger))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.danger))
                            .child("合并冲突 · 选择解决策略："),
                    )
                    .child(
                        action_button(
                            SharedString::from(format!("ours-{id}")),
                            "check",
                            "采用当前",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(25.))
                        .px_2()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.resolve_conflict(
                                id_ours.clone(),
                                p_ours.clone(),
                                "采用当前版本",
                                Resolution::UseCurrent {},
                                cx,
                            )
                        })),
                    )
                    .child(
                        action_button(
                            SharedString::from(format!("theirs-{id}")),
                            "download",
                            "采用传入",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(25.))
                        .px_2()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.resolve_conflict(
                                id_theirs.clone(),
                                p_theirs.clone(),
                                "采用传入版本",
                                Resolution::UseIncoming {},
                                cx,
                            )
                        })),
                    )
                    .child(
                        action_button(
                            SharedString::from(format!("resolved-{id}")),
                            "checkCircle",
                            "标记已解决",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(25.))
                        .px_2()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.resolve_conflict(
                                id_mark.clone(),
                                p_mark.clone(),
                                "标记手动合并已完成",
                                Resolution::MarkResolved {},
                                cx,
                            )
                        })),
                    ),
            );
        }
        container.child(list).into_any_element()
    }
}
