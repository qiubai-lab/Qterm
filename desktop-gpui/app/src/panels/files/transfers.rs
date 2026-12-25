use super::{TransferStats, view::bytes};
use crate::{
    design::{Type, Typography, motion, radius, size, space},
    dialogs::Dialog,
    popover::Popover,
    theme::{mono, tabular_figures},
    ui::{ButtonTone, HoverTipExt, action_button, icon, tool},
    workbench::Workbench,
    workspace::model,
};
use gpui::{prelude::*, *};
use qterm_protocol::files::Entry;
use qterm_runtime::tools::transfers::{Plan, State};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct UploadPreviewItem {
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
}

pub struct UploadConfirmDialog {
    pub block_id: String,
    pub target_env: String,
    pub folder: String,
    pub paths: Vec<PathBuf>,
    pub items: Vec<UploadPreviewItem>,
    pub total_size: u64,
    pub has_dirs: bool,
    pub scroll: ScrollHandle,
}

fn progress(done: u64, total: u64) -> Option<f32> {
    (total != 0).then(|| (done.min(total) as f64 / total as f64) as f32)
}

fn format_speed(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 {
        return "0 B/s".into();
    }
    format!("{}/s", bytes(bps.round() as u64))
}

fn local_paths_size(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

impl Workbench {
    pub(super) fn supports_transfer(&self, id: &str) -> bool {
        self.env.remote.is_some()
            || model::lookup(&self.env.doc, id)
                .is_some_and(|n| super::super::binding(n).0.is_some())
    }
    pub(super) fn select_upload(&mut self, id: String, folder: String, cx: &mut Context<Self>) {
        let mut menu = Popover::new(self.last_pointer)
            .title("上传到当前目录")
            .width(180.);
        for (dir, name, glyph) in [(false, "上传文件…", "file"), (true, "上传文件夹…", "files")]
        {
            let id = id.clone();
            let folder = folder.clone();
            menu = menu.item(glyph, name, move |v, _, cx| {
                v.pick_paths(dir, true, cx, move |v, paths, cx| {
                    v.confirm_upload(id, folder, paths, cx)
                })
            });
        }
        self.open_popover(menu, cx)
    }
    pub(super) fn confirm_upload(
        &mut self,
        id: String,
        folder: String,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(node) = model::lookup(&self.env.doc, &id) else {
            return;
        };
        let (profile, _) = super::super::binding(node);
        let title = self.env.label(&profile);
        let target = self.env.title();
        let mut total_size = 0u64;
        let mut has_dirs = false;
        let items: Vec<UploadPreviewItem> = paths
            .iter()
            .map(|p| {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| p.display().to_string());
                let meta = std::fs::metadata(p).ok();
                let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
                let size = if is_dir {
                    has_dirs = true;
                    None
                } else {
                    let s = meta.map(|m| m.len());
                    if let Some(bytes) = s {
                        total_size = total_size.saturating_add(bytes);
                    }
                    s
                };
                UploadPreviewItem { name, is_dir, size }
            })
            .collect();

        self.show(
            Dialog::new("确认上传").upload_confirm_dialog(UploadConfirmDialog {
                block_id: id,
                target_env: format!("{target} · {title}"),
                folder,
                paths,
                items,
                total_size,
                has_dirs,
                scroll: Default::default(),
            }),
            cx,
        );
    }

    pub(crate) fn submit_upload_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(upload) = self
            .dialogs
            .last()
            .and_then(|d| d.upload_confirm_dialog.as_ref())
        else {
            return;
        };
        let id = upload.block_id.clone();
        let paths = upload.paths.clone();
        let folder = upload.folder.clone();
        self.close_top_dialog(cx);
        self.begin_transfer(id, Plan::Upload { paths, folder }, cx);
    }

    pub(crate) fn upload_confirm_dialog_view(
        &self,
        closing: bool,
        upload: &UploadConfirmDialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let reduced = cx.reduce_motion();
        let count = upload.items.len();
        let summary_size = if upload.total_size > 0 {
            if upload.has_dirs {
                format!("≥ {}", bytes(upload.total_size))
            } else {
                bytes(upload.total_size)
            }
        } else if upload.has_dirs {
            "包含文件夹".into()
        } else {
            "0 B".into()
        };

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .px(px(space::XL))
            .py(px(space::LG))
            .rounded_t(px(radius::XL - 1.))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(32.))
                            .flex_shrink_0()
                            .rounded(px(radius::LG))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("upload", size::ICON_MD, t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                div()
                                    .typo(Type::TITLE)
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child("确认上传"),
                            )
                            .child(
                                div()
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(upload.target_env.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .id("upload-confirm-close")
                    .role(Role::Button)
                    .aria_label("关闭")
                    .hover_tip("关闭 (Esc)", t)
                    .size(px(size::CONTROL_SM))
                    .flex_shrink_0()
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon("close", size::ICON_SM, t.muted))
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let target_strip = div()
            .h(px(34.))
            .flex_shrink_0()
            .px(px(space::MD + 2.))
            .rounded(px(radius::MD))
            .bg(rgb(t.control_bg()))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .child(icon("files", size::ICON_SM, t.accent))
            .child(
                div()
                    .flex_shrink_0()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child("目标目录"),
            )
            .child(
                div()
                    .id("upload-target-folder")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(mono())
                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text_strong))
                    .when(upload.folder.len() > 28, |d| {
                        d.hover_tip(upload.folder.clone(), t)
                    })
                    .child(upload.folder.clone()),
            );

        let mut list = div()
            .id("upload-items-list")
            .max_h(px(148.))
            .overflow_y_scroll()
            .track_scroll(&upload.scroll)
            .flex()
            .flex_col();

        for (idx, item) in upload.items.iter().enumerate() {
            let size_label = match item.size {
                Some(n) => bytes(n),
                None => "文件夹".into(),
            };
            list = list.child(
                div()
                    .h(px(30.))
                    .flex_shrink_0()
                    .px(px(space::MD + 2.))
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .when(idx > 0, |d| d.border_t_1().border_color(rgb(t.subtle)))
                    .child(icon(
                        if item.is_dir { "files" } else { "file" },
                        size::ICON_XS,
                        if item.is_dir { t.accent } else { t.icon },
                    ))
                    .child(
                        div()
                            .id(("upload-item-name", idx))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .typo(Type::BODY_SM)
                            .text_color(rgb(t.text_strong))
                            .when(item.name.len() > 28, |d| d.hover_tip(item.name.clone(), t))
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.muted))
                            .child(size_label),
                    ),
            );
        }

        let files_card = div()
            .rounded(px(radius::MD))
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(28.))
                    .flex_shrink_0()
                    .px(px(space::MD + 2.))
                    .bg(rgb(t.panel_bg()))
                    .border_b_1()
                    .border_color(rgb(t.subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .text_color(rgb(t.muted))
                            .child(format!("待上传内容 · {count} 项")),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .font_features(tabular_figures())
                            .typo(Type::CAPTION.weight(FontWeight::SEMIBOLD))
                            .text_color(rgb(t.accent))
                            .child(summary_size),
                    ),
            )
            .child(list);

        let warning_note = div()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .typo(Type::CAPTION)
            .text_color(rgb(t.dim))
            .child(icon("warning", size::ICON_XS, t.warning))
            .child("若目标目录存在同名文件将被覆盖");

        let body = div()
            .px(px(space::XL))
            .py(px(space::LG))
            .flex()
            .flex_col()
            .gap(px(space::MD))
            .child(target_strip)
            .child(files_card)
            .child(warning_note);

        let footer = div()
            .h(px(50.))
            .flex_shrink_0()
            .px(px(space::XL))
            .rounded_b(px(radius::XL - 1.))
            .bg(rgb(t.panel_bg()))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .items_center()
            .justify_end()
            .gap(px(space::MD))
            .child(
                action_button(
                    "upload-confirm-cancel",
                    "close",
                    "取消",
                    ButtonTone::Default,
                    t,
                    false,
                )
                .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            )
            .child(
                action_button(
                    "upload-confirm-start",
                    "upload",
                    "开始上传",
                    ButtonTone::Primary,
                    t,
                    true,
                )
                .on_click(cx.listener(|v, _, _, cx| v.submit_upload_confirm(cx))),
            );

        let panel = div()
            .id("upload-confirm-dialog")
            .role(Role::Dialog)
            .aria_label("确认上传")
            .w(px(412.))
            .max_w(relative(0.92))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer);

        crate::ui::animate_backdrop(
            div()
                .id("upload-confirm-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .when(!closing, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                    )
                })
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "upload-confirm-out"
                    } else {
                        "upload-confirm-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "upload-confirm-bg-out"
            } else {
                "upload-confirm-bg-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    pub(super) fn select_download(&mut self, id: String, entry: Entry, cx: &mut Context<Self>) {
        let archive = entry.is_directory && self.env.remote.is_some();
        let name = if archive {
            format!("{}.tar", entry.name)
        } else {
            entry.name
        };
        let known_size = if entry.is_directory { 0 } else { entry.size };
        self.save_path(&name, cx, move |v, destination, cx| {
            if let Some(destination) = destination {
                if let Some(state) = v.env.tools.get_mut(&id) {
                    state.files.transfer_stats.total = known_size;
                }
                v.begin_transfer(
                    id,
                    Plan::Download {
                        destination,
                        path: entry.path,
                        directory: entry.is_directory,
                        overwrite: true,
                    },
                    cx,
                )
            }
        });
    }

    fn begin_transfer(&mut self, id: String, plan: Plan, cx: &mut Context<Self>) {
        let endpoint = match self.endpoint(&id) {
            Ok(e) => e,
            Err(e) => {
                self.message(e, cx);
                return;
            }
        };
        let Some(state) = self.env.tools.get_mut(&id) else {
            return;
        };
        if state
            .files
            .ticket
            .as_ref()
            .is_some_and(|t| matches!(t.state, State::Active { .. }))
        {
            self.message("当前面板已有传输任务", cx);
            return;
        }
        let upload = matches!(plan, Plan::Upload { .. });
        let initial_total = match &plan {
            Plan::Upload { paths, .. } => local_paths_size(paths),
            Plan::Download { .. } => state.files.transfer_stats.total,
        };
        state.files.transfer_label = match &plan {
            Plan::Upload { paths, .. } if paths.len() == 1 => {
                let name = paths[0]
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("1 项");
                format!("上传 {name}")
            }
            Plan::Upload { paths, .. } => format!("上传 {} 项", paths.len()),
            Plan::Download { path, .. } => {
                format!("下载 {}", path.rsplit(['/', '\\']).next().unwrap_or(path))
            }
        };
        let now = Instant::now();
        state.files.transfer_stats = TransferStats {
            started: Some(now),
            last_sample: Some((now, 0)),
            done: 0,
            total: initial_total,
            speed_bps: 0.0,
        };
        let (ticket, mut events) = endpoint.transfer(plan, &self.host.handle);
        let token = ticket.id;
        state.files.ticket = Some(ticket);
        let env = self.env.id;
        cx.notify();
        cx.spawn(async move |this, cx| {
            while events.changed().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(65))
                    .await;
                let status = events.borrow_and_update().clone();
                let complete = matches!(status, State::Complete);
                let done = !matches!(status, State::Active { .. });
                let response = this.update(cx, |v, cx| {
                    let Some(current) = v.environment(env) else {
                        return false;
                    };
                    let Some(t) = current.tools.get_mut(&id) else {
                        return false;
                    };
                    let Some(job) = t.files.ticket.as_mut().filter(|ticket| ticket.id == token)
                    else {
                        return false;
                    };
                    let now = Instant::now();
                    let stats = &mut t.files.transfer_stats;
                    match &status {
                        State::Active {
                            done: d,
                            total: tot,
                        } => {
                            stats.done = *d;
                            if *tot > 0 {
                                stats.total = *tot;
                            }
                            if let Some((prev_t, prev_d)) = stats.last_sample {
                                let dt = now.duration_since(prev_t).as_secs_f64();
                                if dt >= 0.08 && *d >= prev_d {
                                    let inst = (*d - prev_d) as f64 / dt;
                                    stats.speed_bps = if stats.speed_bps > 0.0 {
                                        stats.speed_bps * 0.65 + inst * 0.35
                                    } else {
                                        inst
                                    };
                                    stats.last_sample = Some((now, *d));
                                }
                            } else {
                                stats.last_sample = Some((now, *d));
                            }
                            if stats.speed_bps <= 0.0
                                && *d > 0
                                && let Some(started) = stats.started
                            {
                                let elapsed = now.duration_since(started).as_secs_f64().max(0.05);
                                stats.speed_bps = *d as f64 / elapsed;
                            }
                        }
                        State::Complete => {
                            if stats.total > stats.done {
                                stats.done = stats.total;
                            }
                            if stats.done > 0
                                && let Some(started) = stats.started
                            {
                                let elapsed = now.duration_since(started).as_secs_f64().max(0.05);
                                stats.speed_bps = stats.done as f64 / elapsed;
                            }
                        }
                        State::Cancelled | State::Failed(_) => {}
                    }
                    job.state = status;
                    if upload && complete {
                        t.initialized = false
                    }
                    if v.env.id == env {
                        cx.notify()
                    }
                    !done
                });
                if !matches!(response, Ok(true)) {
                    break;
                }
            }
        })
        .detach()
    }

    pub(super) fn progress_view(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let files = &self.env.tools[id].files;
        let ticket = files.ticket.as_ref()?;
        let stats = &files.transfer_stats;
        let t = self.theme();
        let key = id.to_owned();
        let token = ticket.id;
        let label = &files.transfer_label;
        let is_download = label.contains("下载");
        let (title, meta, active, color, border_col, glyph, icon_color, fraction) =
            match &ticket.state {
                State::Active { done, total } => {
                    let effective_total = if *total > 0 { *total } else { stats.total };
                    let fraction = progress(*done, effective_total);
                    let speed = (stats.speed_bps > 0.0)
                        .then(|| format_speed(stats.speed_bps))
                        .unwrap_or_else(|| "计算中…".into());
                    let meta = match fraction {
                        Some(n) => format!(
                            "{:.1}% · {} / {} · {}",
                            n * 100.,
                            bytes(*done),
                            bytes(effective_total),
                            speed
                        ),
                        None => format!("{} · {}", bytes(*done), speed),
                    };
                    (
                        label.clone(),
                        meta,
                        true,
                        t.text_strong,
                        t.group_heading_border(),
                        if is_download { "download" } else { "upload" },
                        t.accent,
                        fraction,
                    )
                }
                State::Complete => {
                    let total_bytes = stats.done.max(stats.total);
                    let meta = if total_bytes > 0 && stats.speed_bps > 0.0 {
                        format!(
                            "100% · {} · {} · 已完成",
                            bytes(total_bytes),
                            format_speed(stats.speed_bps)
                        )
                    } else if total_bytes > 0 {
                        format!("100% · {} · 已完成", bytes(total_bytes))
                    } else {
                        "已完成".into()
                    };
                    (
                        label.clone(),
                        meta,
                        false,
                        t.accent,
                        t.group_heading_border(),
                        "check",
                        t.accent,
                        Some(1.),
                    )
                }
                State::Cancelled => (
                    label.clone(),
                    "已取消".into(),
                    false,
                    t.muted,
                    t.border,
                    "close",
                    t.muted,
                    None,
                ),
                State::Failed(msg) => (
                    format!("{label} · {msg}"),
                    String::new(),
                    false,
                    t.danger,
                    t.danger,
                    "warning",
                    t.danger,
                    None,
                ),
            };
        let reduced = cx.reduce_motion();
        let card = div()
            .flex()
            .items_center()
            .gap(px(space::MD))
            .pl(px(10.))
            .pr(px(space::SM))
            .py(px(space::SM))
            .rounded(px(radius::MD))
            .bg(t.floating_bg())
            .border_1()
            .border_color(rgb(border_col))
            .shadow(t.tooltip_shadow())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon(glyph, size::ICON_SM, icon_color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(space::MD))
                            .child(
                                div()
                                    .id(SharedString::from(format!("transfer-{id}")))
                                    .flex_1()
                                    .min_w_0()
                                    .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                                    .text_color(rgb(color))
                                    .truncate()
                                    .when(title.len() > 36, |d| d.hover_tip(title.clone(), t))
                                    .child(title),
                            )
                            .when(!meta.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(mono())
                                        .font_features(tabular_figures())
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(if active { t.muted } else { color }))
                                        .child(meta),
                                )
                            }),
                    )
                    .when_some(fraction, |d, n| {
                        d.child(
                            div()
                                .w_full()
                                .h(px(4.))
                                .rounded(px(2.))
                                .bg(rgb(t.subtle))
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(n))
                                        .rounded(px(2.))
                                        .bg(rgb(t.accent)),
                                ),
                        )
                    }),
            )
            .child(
                tool(
                    format!("cancel-{id}"),
                    "close",
                    if active { "取消" } else { "" },
                    t,
                    false,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(state) = v.env.tools.get_mut(&key)
                        && let Some(t) = state.files.ticket.as_ref().filter(|t| t.id == token)
                    {
                        if matches!(t.state, State::Active { .. }) {
                            t.cancel()
                        } else {
                            state.files.ticket = None
                        }
                        cx.notify();
                    }
                })),
            );
        Some(
            div()
                .absolute()
                .bottom(px(34.))
                .left(px(space::MD))
                .right(px(space::MD))
                .child(
                    card.with_animation(
                        SharedString::from(format!("transfer-bar-{token}")),
                        Animation::new(motion::duration(motion::BANNER, reduced))
                            .with_easing(motion::ease_out_cubic),
                        move |d, p| {
                            let drift = if reduced { 0. } else { 6.0 * (1.0 - p) };
                            d.relative().top(px(drift)).opacity(p)
                        },
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::progress;

    #[test]
    fn unknown_total_is_not_a_percentage_and_progress_is_clamped() {
        assert_eq!(progress(512, 0), None);
        assert_eq!(progress(50, 100), Some(0.5));
        assert_eq!(progress(200, 100), Some(1.));
        assert_eq!(progress(u64::MAX, 1), Some(1.));
    }
}
