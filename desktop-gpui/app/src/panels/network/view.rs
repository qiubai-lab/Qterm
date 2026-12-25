//! Tauri-faithful Network management pane (`src/network/NetworkPane.tsx` + `network.css`).
use super::{Kind, Row, Workbench, endpoint};
use crate::{
    theme::mono,
    ui::{ButtonTone, action_button, icon, tool_with_hint},
};
use gpui::{prelude::*, *};

const SWITCH_SPRING: SpringConfig = SpringConfig::new(560.0, 40.0, 1.0);

impl Workbench {
    pub(crate) fn network_view(
        &self,
        id: &str,
        profile: &Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let key = id.to_owned();
        let Some(profile) = profile.clone() else {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .p(px(20.))
                .child(icon("network", 28., t.accent))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.muted))
                        .child("选择远程连接"),
                )
                .child(
                    div()
                        .max_w(px(330.))
                        .text_center()
                        .text_size(px(10.))
                        .line_height(px(15.))
                        .text_color(rgb(t.dim))
                        .child(
                            "网络规则按连接配置保存。选择连接后即可创建端口转发或 SOCKS5 代理。",
                        ),
                )
                .child(
                    div().mt(px(4.)).child(
                        action_button(
                            format!("{id}-select"),
                            "connect",
                            "选择连接",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.tool_target(key.clone(), cx))),
                    ),
                )
                .into_any_element();
        };

        let ed = &self.env.tools[id].network_editor;
        let rules = self.env.tools[id].network.as_ref();
        let total = rules.map_or(0, |r| r.rows.len());
        let summary = if self.env.remote.is_some() {
            format!("{total} 条配置 · 本地端点位于服务主机")
        } else {
            format!("{total} 条配置 · 默认停止")
        };

        let toolbar = div()
            .h(px(34.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(8.))
            .bg(t.block_header_background(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(7.))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child("网络实例"),
                    )
                    .child(
                        div()
                            .text_size(px(9.))
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(summary),
                    ),
            )
            .child(
                tool_with_hint(format!("{id}-new"), "plus", "", t, false, "创建网络实例").on_click(
                    cx.listener(move |v, _, _, cx| v.new_rule(key.clone(), profile.clone(), cx)),
                ),
            );

        let mut list = div()
            .id(SharedString::from(format!("network-{id}")))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.scroll)
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(6.));

        if let Some(rules) = rules {
            if rules.rows.is_empty() {
                list = list.child(
                    div()
                        .flex_1()
                        .min_h(px(140.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(7.))
                        .p(px(18.))
                        .child(icon("network", 25., t.accent))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.muted))
                                .child("暂无网络实例"),
                        )
                        .child(
                            div()
                                .max_w(px(300.))
                                .text_center()
                                .text_size(px(10.))
                                .text_color(rgb(t.dim))
                                .child("创建本地、远程端口转发或 SOCKS5 动态代理。"),
                        ),
                );
            } else {
                for rule in &rules.rows {
                    let row = Row::from(rule);
                    let rule_id = row.id.as_ref().unwrap();
                    let running = rules.running.contains(rule_id);
                    let elsewhere = self.env.tools.iter().any(|(other, tool)| {
                        other != id
                            && tool
                                .network
                                .as_ref()
                                .is_some_and(|r| r.running.contains(rule_id))
                    });
                    let busy = self.env.tools[id].running.is_some();
                    let pending = ed.pending.as_ref().filter(|(r, _)| busy && r == rule_id);
                    let transitioning = pending.is_some();
                    let active = running || elsewhere;
                    let editable = !running && !elsewhere && !busy;

                    let dot_color = if transitioning {
                        t.warning
                    } else if active {
                        t.accent
                    } else {
                        t.text_disabled
                    };

                    let (src_icon, src_label, src_addr, dst_icon, dst_label, dst_addr) =
                        self.route_parts(&row);

                    let access_row = row.clone();
                    let toggle_row = row.clone();
                    let toggle_id = id.to_owned();
                    let menu_row = row.clone();
                    let menu_id = id.to_owned();

                    let switch_track_bg = if running { t.accent_bg } else { t.hover };
                    let switch_border = if running {
                        t.group_heading_border()
                    } else {
                        t.border
                    };
                    let thumb_color = if running { t.accent } else { t.muted };
                    let switch_el = div()
                        .id(SharedString::from(format!("{id}-{rule_id}-toggle")))
                        .role(Role::Button)
                        .aria_label(format!(
                            "{} {}",
                            if running { "停止" } else { "启动" },
                            row.name
                        ))
                        .relative()
                        .w(px(38.))
                        .h(px(18.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(switch_track_bg))
                        .border_1()
                        .border_color(rgb(switch_border))
                        .when(busy || elsewhere, |d| d.opacity(0.5))
                        .when(!busy && !elsewhere, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                                v.toggle_rule(toggle_id.clone(), toggle_row.clone(), running, cx)
                            }))
                        })
                        .child(
                            div()
                                .absolute()
                                .left(px(4.))
                                .top_0()
                                .h(px(16.))
                                .flex()
                                .items_center()
                                .text_size(px(9.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(t.accent))
                                .opacity(if running { 1.0 } else { 0.0 })
                                .child("ON"),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(3.))
                                .top_0()
                                .h(px(16.))
                                .flex()
                                .items_center()
                                .text_size(px(9.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(t.dim))
                                .opacity(if running { 0.0 } else { 1.0 })
                                .child("OFF"),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .size(px(12.))
                                .rounded_full()
                                .bg(rgb(thumb_color))
                                .with_spring(
                                    SharedString::from(format!("net-sw-{id}-{rule_id}")),
                                    SpringAnimation::new(SWITCH_SPRING)
                                        .to(if running { 22.0_f32 } else { 2.0_f32 })
                                        .with_epsilon(0.2),
                                    |el, x| el.left(px(x)),
                                ),
                        );

                    let access_btn = div()
                        .id(SharedString::from(format!("{id}-{rule_id}-access")))
                        .role(Role::Button)
                        .h(px(26.))
                        .w(px(50.))
                        .flex_shrink_0()
                        .px(px(6.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .text_size(px(9.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.muted))
                        .hover(move |s| {
                            s.bg(rgb(t.accent_bg))
                                .border_color(rgb(t.group_heading_border()))
                                .text_color(rgb(t.accent))
                        })
                        .child(icon(
                            if row.kind == Kind::Socks {
                                "browser"
                            } else {
                                "copy"
                            },
                            12.,
                            t.icon,
                        ))
                        .child(if row.kind == Kind::Socks {
                            "代理"
                        } else {
                            "复制"
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.network_access(access_row.clone(), active, cx)
                        }));

                    let subtitle = format!(
                        "{}{}",
                        row.kind.name(),
                        if row.exposed {
                            " · 对外监听"
                        } else {
                            " · 仅本机"
                        }
                    );

                    list = list.child(
                        div()
                            .id(SharedString::from(format!("{id}-rule-{rule_id}")))
                            .role(Role::ListItem)
                            .min_h(px(58.))
                            .px(px(8.))
                            .py(px(7.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if active {
                                rgb(t.group_heading_border()).into()
                            } else {
                                transparent_black()
                            })
                            .when(active, |d| d.bg(rgb(t.group_heading_bg())))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                    v.last_pointer = e.position;
                                    v.network_menu(menu_id.clone(), menu_row.clone(), editable, cx);
                                }),
                            )
                            .child(
                                div()
                                    .size(px(6.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(rgb(dot_color)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text_strong))
                                            .truncate()
                                            .child(row.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(3.))
                                                    .min_w_0()
                                                    .child(icon(src_icon, 11., t.muted))
                                                    .child(
                                                        div()
                                                            .text_size(px(9.))
                                                            .text_color(rgb(t.dim))
                                                            .child(src_label),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(mono())
                                                            .text_size(px(9.))
                                                            .text_color(rgb(t.muted))
                                                            .truncate()
                                                            .child(src_addr),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(9.))
                                                    .text_color(rgb(t.text_disabled))
                                                    .child("→"),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(3.))
                                                    .min_w_0()
                                                    .child(icon(dst_icon, 11., t.muted))
                                                    .child(
                                                        div()
                                                            .text_size(px(9.))
                                                            .text_color(rgb(t.dim))
                                                            .child(dst_label),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(mono())
                                                            .text_size(px(9.))
                                                            .text_color(rgb(t.muted))
                                                            .truncate()
                                                            .child(dst_addr),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.))
                                            .text_color(rgb(t.dim))
                                            .truncate()
                                            .child(subtitle),
                                    ),
                            )
                            .child(access_btn)
                            .child(switch_el),
                    );
                }
            }
        }

        let scroll_block = id.to_owned();
        let reduced = cx.reduce_motion();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .on_scroll(cx.listener(move |v, _, _, cx| {
                        v.poke_scroll(
                            scroll_block.clone(),
                            crate::workbench::ScrollSlot::Network,
                            cx,
                        )
                    }))
                    .child(list)
                    .child(crate::ui::overlay_scrollbar(
                        format!("network-{id}"),
                        crate::ui::ScrollMetrics::Handle(ed.scroll.clone()),
                        ed.scroll_reveal,
                        t,
                        reduced,
                    )),
            )
            .into_any_element()
    }

    fn route_parts(
        &self,
        row: &Row,
    ) -> (
        &'static str,
        &'static str,
        String,
        &'static str,
        &'static str,
        String,
    ) {
        let local_label = if self.env.remote.is_some() {
            "服务主机"
        } else {
            "本地"
        };
        let bind_addr = endpoint(&row.bind, &row.port);
        match row.kind {
            Kind::Remote => (
                "server",
                "远程",
                bind_addr,
                "computer",
                local_label,
                endpoint(&row.host, &row.target),
            ),
            Kind::Socks => (
                "computer",
                local_label,
                bind_addr,
                "server",
                "远程网络",
                "动态目标".to_owned(),
            ),
            Kind::Local => (
                "computer",
                local_label,
                bind_addr,
                "server",
                "远程",
                endpoint(&row.host, &row.target),
            ),
        }
    }
}
