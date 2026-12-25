//! Tauri-faithful ServerManager shell & sidebar (`src/remoteRuntime/ServerManager.tsx`).
use super::manager::ServerManager;
use crate::{
    dialogs::Dialog,
    theme::mono,
    ui::{icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_client::Access;

const SEL_SPRING: SpringConfig = SpringConfig::new(520.0, 42.0, 1.0);
const ROW_STRIDE: f32 = 47.0;

impl Workbench {
    pub(crate) fn server_origin_connected(&self, origin: &str) -> bool {
        std::iter::once(&self.env).chain(&self.parked).any(|e| {
            e.remote.as_ref().is_some_and(|r| {
                r.client.origin() == origin
                    && !matches!(
                        r.access,
                        Access::Expired | Access::Replaced | Access::Closed
                    )
            })
        })
    }

    pub(crate) fn server_origin_is_active(&self, origin: &str) -> bool {
        self.env
            .remote
            .as_ref()
            .is_some_and(|r| r.client.origin() == origin)
    }

    pub(crate) fn server_manager_view(
        &self,
        d: &Dialog,
        mgr: &ServerManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let count_text = format!("{} 台服务器", mgr.entries.len());

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_4()
            .px(px(18.))
            .py(px(13.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(30.))
                            .flex_shrink_0()
                            .rounded(px(8.))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("server", 15., t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .text_color(rgb(t.text_strong))
                                    .child("服务器管理"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .text_color(rgb(t.dim))
                                    .child("连接远程工作台"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(t.dim))
                            .child(count_text),
                    )
                    .child(
                        tool("dialog-dismiss", "close", "", t, false)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    ),
            );

        let sidebar = self.server_manager_sidebar(mgr, cx);
        let editor = self.server_manager_editor(d, mgr, a11y, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("服务器管理")
            .flex()
            .flex_col()
            .w(px(700.))
            .max_w(relative(0.94))
            .h(px(494.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(editor));

        let reduced = cx.reduce_motion();
        let closing = d.closing;
        crate::ui::animate_backdrop(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "server-mgr-out"
                    } else {
                        "server-mgr-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "server-mgr-scrim-out"
            } else {
                "server-mgr-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    fn server_manager_sidebar(&self, mgr: &ServerManager, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(6.))
            .pb(px(3.))
            .text_size(px(9.))
            .child(div().text_color(rgb(t.muted)).child("服务器"))
            .child(
                div()
                    .font_family(mono())
                    .font_features(crate::theme::tabular_figures())
                    .text_color(rgb(t.dim))
                    .child(format!("{:02}", mgr.entries.len())),
            );

        let add_btn = div()
            .id("srv-add-new")
            .role(Role::Button)
            .h(px(crate::design::size::CONTROL_MD))
            .px(px(8.))
            .rounded(px(crate::design::radius::MD))
            .cursor_pointer()
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(if mgr.selected.is_none() {
                t.accent
            } else {
                t.border
            }))
            .shadow(t.button_surface_shadow(false))
            .hover(move |s| s.bg(rgb(t.hover)))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(10.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(t.text))
            .child(icon("plus", 13., t.accent))
            .child("添加服务器")
            .on_click(cx.listener(|v, _, _, cx| {
                if let Some(m) = v.dialogs.last_mut().and_then(|d| d.server_manager.as_mut()) {
                    m.select(None);
                }
                v.marked.abandon();
                cx.notify();
            }));

        let mut list_inner = div().relative().flex().flex_col().gap(px(2.));
        if let Some(sel) = mgr.selected {
            list_inner = list_inner.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .h(px(45.))
                    .rounded(px(crate::design::radius::MD))
                    .overflow_hidden()
                    .bg(t.active_row_bg())
                    .border_1()
                    .border_color(rgb(t.selection_border()))
                    .with_spring(
                        "srv-sel-pill",
                        SpringAnimation::new(SEL_SPRING)
                            .to(sel as f32 * ROW_STRIDE)
                            .with_epsilon(0.35),
                        |el, y| el.top(px(y)),
                    ),
            );
        }

        for (i, entry) in mgr.entries.iter().enumerate() {
            let selected = mgr.selected == Some(i);
            let connected = self.server_origin_connected(&entry.origin);
            list_inner = list_inner.child(
                div()
                    .id(("srv-row", i))
                    .role(Role::ListItem)
                    .aria_selected(selected)
                    .h(px(45.))
                    .px(px(6.))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .when(!selected, |d| d.hover(move |s| s.bg(rgb(t.hover))))
                    .child(
                        div()
                            .size(px(25.))
                            .flex_shrink_0()
                            .rounded(px(5.))
                            .bg(rgb(t.accent_bg))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if connected { "serverSolid" } else { "server" },
                                13.,
                                t.accent,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if selected { t.text_strong } else { t.muted }))
                                    .truncate()
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .text_size(px(9.))
                                    .line_height(px(11.))
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(entry.origin.clone()),
                            ),
                    )
                    .when(connected, |row| {
                        row.child(div().size(px(5.)).rounded_full().bg(rgb(t.accent)))
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(m) =
                            v.dialogs.last_mut().and_then(|d| d.server_manager.as_mut())
                        {
                            m.select(Some(i));
                        }
                        v.marked.abandon();
                        cx.notify();
                    })),
            );
        }

        let scroll = div()
            .id("srv-list-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&mgr.list_scroll)
            .when(mgr.entries.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .pt(px(30.))
                        .px(px(6.))
                        .child(icon("server", 20., t.dim))
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(t.muted))
                                .child("尚未添加服务器"),
                        )
                        .child(
                            div()
                                .text_size(px(9.))
                                .text_color(rgb(t.dim))
                                .text_center()
                                .child("保存常用地址，快速切换"),
                        ),
                )
            })
            .when(!mgr.entries.is_empty(), |d| d.child(list_inner));

        div()
            .w(px(192.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .p(px(8.))
            .gap(px(6.))
            .bg(rgb(t.panel_bg()))
            .border_r_1()
            .border_color(rgb(t.border))
            .child(heading)
            .child(add_btn)
            .child(scroll)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(5.))
                    .px(px(5.))
                    .pt(px(5.))
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(9.))
                    .text_color(rgb(t.dim))
                    .child(icon("computer", 12., t.dim))
                    .child("地址仅保存在此设备"),
            )
    }
}
