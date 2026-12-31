use super::{Cursor, LogDialog, view::Controls};
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::{mono, tabular_figures},
    ui::{HoverTipExt, empty_state, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::configuration_sync::{Direction, History};

#[derive(Default)]
pub(super) struct SyncLog {
    pub loaded: bool,
    pub cursor: Cursor,
    loading: bool,
    error: Option<&'static str>,
    records: Vec<History>,
    direction: Option<Direction>,
}

impl SyncLog {
    pub(super) fn visible(&self) -> impl Iterator<Item = &History> {
        self.records
            .iter()
            .filter(|h| self.direction.is_none_or(|dir| h.direction == dir))
    }
    fn filter(&mut self, direction: Option<Direction>) {
        self.direction = direction;
        self.cursor = Cursor::default();
    }
}

impl Workbench {
    pub(super) fn refresh_sync_log(&mut self, cx: &mut Context<Self>) {
        let Some(log) = self.dialogs.last_mut().and_then(|d| d.log_dialog.as_mut()) else {
            return;
        };
        if log.sync.loading {
            return;
        }
        log.sync.loading = true;
        log.sync.error = None;
        cx.notify();
        self.read_sync_history(cx, |d, result| {
            let Some(log) = d.log_dialog.as_mut() else {
                return;
            };
            let state = &mut log.sync;
            state.loading = false;
            state.loaded = true;
            match result {
                Ok(records) => {
                    state.records = records;
                    state.cursor = Cursor::default();
                }
                Err(message) => state.error = Some(message),
            }
        });
    }

    pub(super) fn sync_log_controls(&self, log: &LogDialog, cx: &mut Context<Self>) -> Controls {
        let t = self.theme();
        let state = &log.sync;
        let origin = self.env.title();
        let filters = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(self.log_segments(
                "log-sync-direction",
                ["全部", "到本机", "到服务端"],
                match state.direction {
                    None => 0,
                    Some(Direction::Download) => 1,
                    Some(Direction::Upload) => 2,
                },
                |v, i, cx| {
                    if let Some(log) = v.dialogs.last_mut().and_then(|d| d.log_dialog.as_mut()) {
                        log.sync
                            .filter([None, Some(Direction::Download), Some(Direction::Upload)][i]);
                        cx.notify();
                    }
                },
                cx,
            ))
            .child(
                div()
                    .id("sync-origin")
                    .min_w_0()
                    .max_w(px(240.))
                    .truncate()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .hover_tip(origin.clone(), t)
                    .child(origin),
            );
        let count = log.sync_records().count();
        Controls {
            filters,
            actions: div(),
            status: if state.loading {
                "加载中…".into()
            } else if state.error.is_some() {
                "读取失败".into()
            } else {
                format!("共 {count} 条")
            },
            warning: state.error.is_some(),
            hint: state
                .error
                .unwrap_or("仅显示本机与当前服务端最近 30 次成功同步")
                .into(),
        }
    }

    pub(super) fn sync_log_body(&self, log: &LogDialog, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let state = &log.sync;
        let mut rows = div()
            .id("sync-log-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&state.cursor.scroll)
            .flex()
            .flex_col()
            .p(px(space::SM))
            .gap(px(space::XXS));
        if log.sync_records().next().is_none() {
            let (title, desc) = if state.loading {
                ("正在读取同步记录…", "")
            } else if let Some(error) = state.error {
                ("无法读取同步记录", error)
            } else if state.records.is_empty() {
                ("暂无同步记录", "与当前服务端成功同步后，记录会显示在这里。")
            } else {
                ("该方向暂无同步记录", "选择「全部」查看其他方向的记录。")
            };
            rows = rows.child(empty_state("sync", title, desc, t));
        }
        for (index, h) in log.sync_records().enumerate() {
            let active = index == state.cursor.selected;
            let selected_ink = (active && t.high_contrast).then_some(t.selection_foreground);
            let upload = h.direction == Direction::Upload;
            let mut row = div()
                .id(("sync-log-line", index))
                .role(Role::ListItem)
                .aria_selected(active)
                .relative()
                .overflow_hidden()
                .flex()
                .items_center()
                .h(px(size::ROW_DETAIL))
                .flex_shrink_0()
                .rounded(px(radius::MD))
                .gap(px(space::MD))
                .px(px(space::MD))
                .cursor_pointer()
                .border_1()
                .border_color(if active {
                    t.sidebar_active_pill_border().into()
                } else {
                    transparent_black()
                })
                .when(active, |r| {
                    r.bg(t.sidebar_active_pill_bg())
                        .shadow(t.sidebar_active_row_shadow())
                        .child(
                            div()
                                .absolute()
                                .left(px(2.))
                                .top(px(8.))
                                .bottom(px(8.))
                                .w(px(2.))
                                .rounded_full()
                                .bg(rgb(t.selection_marker)),
                        )
                })
                .when(!active, |r| {
                    r.hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(log) = v.dialogs.last_mut().and_then(|d| d.log_dialog.as_mut()) {
                        log.sync.cursor.selected = index;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .w(px(130.))
                        .pl(px(space::XS))
                        .flex_shrink_0()
                        .font_family(mono())
                        .font_features(tabular_figures())
                        .typo(Type::CAPTION)
                        .text_color(rgb(selected_ink.unwrap_or(t.muted)))
                        .child(super::time((h.time as i64).saturating_mul(1000))),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(space::SM))
                        .child(icon(
                            if upload { "upload" } else { "download" },
                            size::ICON_SM,
                            selected_ink.unwrap_or(t.accent),
                        ))
                        .child(
                            div()
                                .typo(Type::BODY_SM)
                                .text_color(rgb(selected_ink.unwrap_or(t.text_strong)))
                                .child(if upload {
                                    "本机 → 服务端"
                                } else {
                                    "服务端 → 本机"
                                }),
                        ),
                );
            for (n, color) in [
                (h.added, t.accent),
                (h.updated, t.text_strong),
                (h.skipped, t.muted),
            ] {
                row = row.child(
                    div()
                        .w(relative(0.12))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .typo(Type::BODY_SM)
                        .font_features(tabular_figures())
                        .text_color(rgb(selected_ink.unwrap_or(if n == 0 {
                            t.dim
                        } else {
                            color
                        })))
                        .child(n.to_string()),
                );
            }
            rows = rows.child(row);
        }
        let mut head = div()
            .h(px(28.))
            .px(px(space::LG))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(space::MD))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .typo(Type::MICRO)
            .text_color(rgb(t.dim))
            .child(div().w(px(130.)).flex_shrink_0().child("时间 (UTC)"))
            .child(div().flex_1().child("同步方向"));
        for label in ["新增", "更新", "跳过"] {
            head = head.child(
                div()
                    .w(relative(0.12))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(label),
            );
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(rows)
    }
}

#[cfg(test)]
mod tests {
    use crate::servers::log::{LogDialog, LogTab};
    use qterm_core::domain::configuration_sync::{Direction, History};

    #[test]
    fn direction_filters_preserve_order_and_reset_only_the_sync_cursor() {
        let record = |direction, time| History {
            operation: String::new(),
            time,
            direction,
            added: 1,
            updated: 0,
            skipped: 0,
        };
        let mut log = LogDialog::default();
        log.access.cursor.selected = 3;
        log.access.filter.success = Some(false);
        log.sync.records = vec![
            record(Direction::Download, 3),
            record(Direction::Upload, 2),
            record(Direction::Download, 1),
        ];
        log.tab = LogTab::Sync;
        log.move_selection(false);
        assert_eq!(log.sync.cursor.selected, 1);
        log.sync.filter(Some(Direction::Download));
        assert_eq!(log.sync.cursor.selected, 0);
        let times = |log: &LogDialog| log.sync_records().map(|r| r.time).collect::<Vec<_>>();
        assert_eq!(times(&log), [3, 1]);
        log.sync.filter(Some(Direction::Upload));
        log.move_selection(false);
        assert_eq!(log.sync.cursor.selected, 0);
        assert_eq!(times(&log), [2]);
        log.sync.filter(None);
        assert_eq!(times(&log), [3, 2, 1]);
        assert_eq!(log.access.cursor.selected, 3);
        assert_eq!(log.access.filter.success, Some(false));
    }
}
