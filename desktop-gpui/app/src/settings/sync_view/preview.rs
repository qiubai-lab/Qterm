use super::{Wizard, check_mark};
use crate::{
    design::{Type, Typography, motion, radius, size, space},
    theme::tabular_figures,
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::configuration_sync::{Action, Choice, Data, Key, Kind};
use qterm_runtime::configuration_sync::SyncSession;
use std::collections::HashMap;

fn description(data: &Data) -> String {
    use qterm_core::domain::network::ForwardRuleKind;
    match data {
        Data::Profile {
            host,
            username,
            port,
            ..
        } => format!("{username}@{host}:{port}"),
        Data::Credential { private, .. } => if *private { "私钥" } else { "密码" }.into(),
        Data::Network { rule, .. } => match rule {
            ForwardRuleKind::Local {
                bind_host,
                bind_port,
                target_host,
                target_port,
            } => format!("本地 {bind_host}:{bind_port} → {target_host}:{target_port}"),
            ForwardRuleKind::Remote {
                bind_host,
                bind_port,
                target_host,
                target_port,
            } => format!("远程 {bind_host}:{bind_port} → {target_host}:{target_port}"),
            ForwardRuleKind::Socks5 {
                bind_host,
                bind_port,
            } => format!("SOCKS5 {bind_host}:{bind_port}"),
        },
        Data::Group => "连接分组".into(),
    }
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Profile => "连接",
        Kind::Group => "分组",
        Kind::Credential => "凭证",
        Kind::Network => "网络",
    }
}

const CHOICE: f32 = 38.;
const CHOICE_ALL: f32 = 58.;
const CHOICE_INSET: f32 = 2.;

impl Workbench {
    /// Segmented keep / replace / copy control with a spring-driven thumb.
    /// Every segment has a fixed width, so the thumb only moves horizontally.
    fn conflict_actions(
        &self,
        index: usize,
        key: Option<Key>,
        selection: Option<Choice>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let width = if key.is_none() { CHOICE_ALL } else { CHOICE };
        let options = [
            ("保留", Choice::Keep),
            ("覆盖", Choice::Replace),
            ("另存", Choice::Copy),
        ];
        let mut group = div()
            .relative()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::CONTROL_SM))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(t.border))
            .overflow_hidden()
            .bg(rgb(t.control_bg()));
        if let Some(slot) = options.iter().position(|(_, c)| Some(*c) == selection) {
            group = group.child(
                div()
                    .absolute()
                    .top(px(CHOICE_INSET))
                    .bottom(px(CHOICE_INSET))
                    .w(px(width - 2. * CHOICE_INSET))
                    .rounded(px(radius::SM))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .with_spring(
                        ("sync-choice-thumb", index),
                        SpringAnimation::new(motion::SPRING_CONTROL)
                            .to(slot as f32 * width)
                            .with_epsilon(0.25),
                        |thumb, x| thumb.left(px(x + CHOICE_INSET)),
                    ),
            );
        }
        for (i, (title, choice)) in options.into_iter().enumerate() {
            let selected = selection == Some(choice);
            let target = key.clone();
            let text = if target.is_none() {
                format!("全部{title}")
            } else {
                title.to_owned()
            };
            group = group.child(
                div()
                    .id(("sync-choice", index * 3 + i))
                    .role(Role::Button)
                    .aria_label(text.clone())
                    .aria_selected(selected)
                    .h_full()
                    .w(px(width))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .typo(Type::LABEL)
                    .cursor_pointer()
                    .text_color(rgb(if selected { t.accent } else { t.muted }))
                    .when(!selected, |b| {
                        b.hover(move |h| h.text_color(rgb(t.text_strong)))
                    })
                    .child(text)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.sync_edit(cx, |w| {
                            w.change(|session| {
                                if let Some(key) = target.as_ref() {
                                    session.selection.choices.insert(key.clone(), choice);
                                } else {
                                    for r in session.preview.rows.iter().filter(|r| r.conflict) {
                                        session.selection.choices.insert(r.source.clone(), choice);
                                    }
                                }
                            })
                        })
                    })),
            );
        }
        group
    }

    pub(super) fn sync_preview(&self, w: &Wizard, s: &SyncSession, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let rows: HashMap<_, _> = s
            .preview
            .rows
            .iter()
            .map(|r| (r.source.clone(), r))
            .collect();
        let count = |a| rows.values().filter(|r| r.action == a).count();
        let mut summary = div()
            .flex()
            .items_center()
            .gap(px(space::XL))
            .h(px(size::NOTICE_HEIGHT))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.subtle))
            .px(px(space::XL));
        for (name, n, color) in [
            ("新增", count(Action::Add), t.accent),
            ("更新", count(Action::Update), t.text_strong),
            (
                "跳过",
                count(Action::Skip) + count(Action::Blocked),
                t.muted,
            ),
            ("冲突", count(Action::Conflict), t.warning),
        ] {
            summary = summary.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(
                        div()
                            .size(px(space::SM))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(if n == 0 { t.border } else { color })),
                    )
                    .child(
                        div()
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.muted))
                            .child(name),
                    )
                    .child(
                        div()
                            .typo(Type::BODY_STRONG)
                            .font_features(tabular_figures())
                            .text_color(rgb(if n == 0 { t.dim } else { color }))
                            .child(n.to_string()),
                    ),
            );
        }
        if rows.values().any(|r| r.conflict) {
            let mut choices = rows.values().filter(|r| r.conflict).map(|r| {
                s.selection
                    .choices
                    .get(&r.source)
                    .copied()
                    .unwrap_or_default()
            });
            let uniform = choices.next().filter(|first| choices.all(|c| c == *first));
            summary = summary
                .child(div().flex_1())
                .child(self.conflict_actions(0, None, uniform, cx));
        }
        let mut col = div()
            .id("sync-items")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .px(px(space::XL));
        let mut n = 0;
        for (i, item) in s
            .source()
            .iter()
            .enumerate()
            .filter(|(_, i)| i.kind().selected(w.options))
        {
            n += 1;
            let key = item.key();
            let row = rows.get(&key);
            let checked = !s.selection.excluded.contains(&key);
            let (status, color, tint) = match row.map(|r| r.action) {
                Some(Action::Add) => ("新增", t.accent, t.accent_bg),
                Some(Action::Update) => ("更新", t.accent, t.accent_bg),
                Some(Action::Skip) => ("跳过", t.muted, t.surface),
                Some(Action::Conflict) => ("冲突", t.warning, t.warning_bg),
                Some(Action::Blocked) => ("无法同步", t.warning, t.warning_bg),
                None => ("未选", t.dim, t.surface),
            };
            let source = description(&item.data);
            let description = match row.and_then(|r| r.previous.as_ref()).map(description) {
                Some(previous) if previous != source => format!("目标 {previous} · 来源 {source}"),
                _ => source,
            };
            let note = row.map_or("", |r| r.note);
            let detail = if note.is_empty() {
                description
            } else {
                format!("{note} · {description}")
            };
            let name = if let Some(row) = row
                && !row.target.is_empty()
                && row.target != item.name
            {
                format!("{} → {}", item.name, row.target)
            } else {
                item.name.clone()
            };
            let toggle = key.clone();
            let mut line = div()
                .flex()
                .items_center()
                .gap(px(space::MD))
                .h(px(size::ROW_DETAIL + space::XS))
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(t.subtle))
                .child(
                    div()
                        .id(("sync-line", i))
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .aria_selected(checked)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(space::MD))
                        .flex_1()
                        .min_w_0()
                        .child(check_mark(("sync-line-check", i), checked, t))
                        .child(icon(
                            match item.kind() {
                                Kind::Group => "files",
                                Kind::Credential => "key",
                                Kind::Profile => "server",
                                Kind::Network => "network",
                            },
                            size::ICON_XS,
                            t.icon,
                        ))
                        .child(
                            div()
                                .typo(Type::LABEL)
                                .text_color(rgb(t.muted))
                                .child(label(item.kind())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().child(name))
                                .child(
                                    div()
                                        .truncate()
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.muted))
                                        .child(detail.clone()),
                                ),
                        )
                        .hover_tip(detail, t)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.sync_edit(cx, |w| {
                                w.change(|s| {
                                    if !s.selection.excluded.remove(&toggle) {
                                        s.selection.excluded.insert(toggle.clone());
                                    }
                                })
                            })
                        })),
                )
                .child(
                    div()
                        .rounded(px(radius::SM))
                        .px(px(space::SM))
                        .bg(rgb(tint))
                        .h(px(size::CONTROL_XS))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .text_color(rgb(color))
                        .typo(Type::LABEL)
                        .child(status),
                );

            if row.is_some_and(|r| r.conflict) {
                let selected = s.selection.choices.get(&key).copied().unwrap_or_default();
                line = line.child(self.conflict_actions(i + 1, Some(key), Some(selected), cx));
            }
            col = col.child(line);
        }
        if n == 0 {
            col = col.child(crate::ui::empty_state(
                "sync",
                "没有可同步的数据",
                "请返回并选择其他数据类型。",
                t,
            ));
        }
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .child(summary)
            .child(col)
    }
}
