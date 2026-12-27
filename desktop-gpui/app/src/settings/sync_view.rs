//! Compact bidirectional sync entry and shared shell for the per-operation wizard.
mod preview;
use super::sync::{Step, Wizard};
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    dialogs::Dialog,
    theme::{Theme, tabular_figures},
    ui::{
        ButtonTone, HoverTipExt, action_button, dialog_shell, feedback_slot, icon,
        primary_progress, tool,
    },
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::configuration_sync::{Action, Direction, Kind};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

const SYNC_WIDTH: f32 = 532.;
const SYNC_HEIGHT: f32 = 364.;
const STEPPER: f32 = 36.;
const TYPE_CARD: f32 = 52.;
const FIELD_ROW: f32 = 36.;
const FIELD_LABEL: f32 = 104.;
const BADGE: f32 = 30.;
const RESULT_MARK: f32 = 44.;
const STAT_ROW: f32 = 52.;

fn timestamp(seconds: u64) -> String {
    chrono::DateTime::from_timestamp(seconds as i64, 0)
        .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default()
}

/// Per-channel blend for spring-driven tone changes. `p` is clamped so a
/// spring that settles from either side never paints outside the two tones.
fn mix(from: u32, to: u32, p: f32) -> u32 {
    let p = p.clamp(0., 1.);
    let channel = |shift: u32| {
        let a = ((from >> shift) & 0xff) as f32;
        let b = ((to >> shift) & 0xff) as f32;
        ((a + (b - a) * p).round() as u32 & 0xff) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Soft, critically damped 0 → 1 spring for selection tone.
fn tone(on: bool) -> SpringAnimation<f32> {
    SpringAnimation::new(motion::SPRING_TONE)
        .to(if on { 1. } else { 0. })
        .with_epsilon(0.004)
}

fn symbol(glyph: &'static str, t: Theme) -> Div {
    div()
        .size(px(size::CONTROL_MD))
        .flex_shrink_0()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(t.group_heading_border()))
        .bg(rgb(t.accent_bg))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, size::ICON_MD, t.accent))
}

/// Animated checkbox. The fill and border blend with a spring and the check
/// glyph scales in, all inside a fixed 16 px box.
pub(super) fn check_mark(id: impl Into<ElementId>, on: bool, t: Theme) -> AnyElement {
    div()
        .size(px(size::ICON_MD))
        .flex_shrink_0()
        .rounded(px(radius::SM))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .with_spring(id, tone(on), move |b, p| {
            let scale = 0.55 + 0.45 * p.clamp(0., 1.);
            b.border_color(rgb(mix(t.border, t.accent, p)))
                .bg(rgb(mix(t.control_bg(), t.accent, p)))
                .child(
                    div().opacity(p.clamp(0., 1.)).child(
                        svg()
                            .path("check.svg")
                            .size(px(size::ICON_XS))
                            .flex_shrink_0()
                            .text_color(rgb(t.accent_contrast))
                            .with_transformation(Transformation::scale(size(scale, scale))),
                    ),
                )
        })
        .into_any_element()
}

/// Header badge. The sync glyph turns while a verification or commit runs.
fn header_badge(glyph: &'static str, busy: bool, reduced: bool, t: Theme) -> Div {
    let mark = svg()
        .path(format!("{glyph}.svg"))
        .size(px(size::ICON_MD))
        .flex_shrink_0()
        .text_color(rgb(t.accent))
        .when(busy && !reduced, |s| {
            s.with_timed_transformation(TimedTransformation::rotation(
                motion::duration(motion::SPINNER, reduced),
                Transformation::default(),
            ))
        });
    div()
        .size(px(BADGE))
        .flex_shrink_0()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(t.group_heading_border()))
        .bg(rgb(t.accent_bg))
        .flex()
        .items_center()
        .justify_center()
        .child(mark)
}

fn step_index(step: Step) -> usize {
    match step {
        Step::Types => 0,
        Step::Verify => 1,
        Step::Preview => 2,
        Step::Done => 3,
    }
}

/// Three equal columns over a hairline track. The accent fill springs to the
/// end of the current column, so progress reads at a glance.
fn stepper(step: Step, t: Theme) -> Div {
    let active = step_index(step);
    let mut row = div()
        .relative()
        .h(px(STEPPER))
        .flex_shrink_0()
        .flex()
        .items_center();
    for (index, label) in ["选择内容", "身份验证", "确认同步"].into_iter().enumerate() {
        let complete = index < active;
        let current = index == active;
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(space::XL))
                .flex()
                .items_center()
                .gap(px(space::SM))
                .with_spring(("sync-step", index), tone(current), move |col, p| {
                    let base = if complete { t.accent_bg } else { t.surface };
                    let ring = if complete {
                        t.group_heading_border()
                    } else {
                        t.border
                    };
                    let dot = div()
                        .size(px(size::ICON_LG))
                        .flex_shrink_0()
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(mix(ring, t.accent, p)))
                        .bg(rgb(mix(base, t.accent, p)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .typo(Type::MICRO)
                        .font_features(tabular_figures())
                        .text_color(rgb(mix(t.muted, t.accent_contrast, p)))
                        .when(complete, |d| {
                            d.child(icon(
                                "check",
                                size::ICON_XS - 2.,
                                mix(t.accent, t.accent_contrast, p),
                            ))
                        })
                        .when(!complete, |d| d.child((index + 1).to_string()));
                    let ink = if complete { t.text } else { t.muted };
                    col.child(dot).child(
                        div()
                            .min_w_0()
                            .truncate()
                            .typo(Type::LABEL)
                            .text_color(rgb(mix(ink, t.text_strong, p)))
                            .child(label),
                    )
                }),
        );
    }
    let progress = ((active + 1) as f32 / 3.).min(1.);
    row.child(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(1.))
            .bg(rgb(t.subtle)),
    )
    .child(
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .h(px(2.))
            .rounded_full()
            .bg(rgb(t.accent))
            .with_spring(
                "sync-progress",
                SpringAnimation::new(motion::SPRING_CONTROL)
                    .to(progress)
                    .with_epsilon(0.002),
                |bar, p| bar.w(relative(p.clamp(0., 1.))),
            ),
    )
}

/// Compact direction line for the header subtitle. The target end is tinted.
fn route(w: &Wizard, t: Theme) -> Div {
    let upload = w.direction == Direction::Upload;
    let endpoint = |local: bool| {
        let target = local != upload;
        let color = if target { t.accent } else { t.muted };
        let label = if local {
            "本机".to_owned()
        } else {
            w.origin.clone()
        };
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(space::XS))
            .text_color(rgb(color))
            .when(local, |d| d.flex_shrink_0())
            .child(icon(
                if local { "computer" } else { "server" },
                size::ICON_XS,
                color,
            ))
            .child(
                div()
                    .id(if local { "sync-machine" } else { "sync-server" })
                    .truncate()
                    .when(!local && label.chars().count() > 40, |d| {
                        d.hover_tip(label.clone(), t)
                    })
                    .child(label),
            )
    };
    div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(px(space::SM))
        .typo(Type::CAPTION)
        .child(endpoint(upload))
        .child(icon("forward", size::ICON_XS, t.dim))
        .child(endpoint(!upload))
}

/// Each step settles in with a short fade and rise. Keyed by step so the
/// entrance replays on every forward or backward move, and only then.
fn page(step: Step, content: impl IntoElement) -> impl IntoElement {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(content)
        .with_animation(
            ("sync-page", step as usize),
            Animation::new(motion::duration(motion::PAGE + 50, false))
                .with_easing(motion::ease_out_cubic),
            |el, p| el.opacity(p).top(px((1. - p) * 6.)),
        )
}

fn fingerprint(message: &str, danger: bool) -> u64 {
    let mut h = DefaultHasher::new();
    message.hash(&mut h);
    danger.hash(&mut h);
    h.finish()
}

impl Workbench {
    pub(super) fn sync_card(
        &self,
        ed: &super::editor::SettingsEditor,
        compact: bool,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let hint = match &self.env.remote {
            _ if ed.local => Some("连接服务端后可同步配置"),
            Some(s) if !self.env.locked && s.client.access() == qterm_client::Access::Ready => {
                (!s.client.sync_available()).then_some("请使用 HTTPS 或回环地址")
            }
            _ => Some("请先连接并解锁工作区"),
        };
        let enabled = hint.is_none();
        let status = hint.map(str::to_owned).unwrap_or_else(|| {
            ed.last_sync
                .map(|h| format!("上次同步  {}", timestamp(h)))
                .unwrap_or_else(|| "增量同步连接、凭证和网络规则".into())
        });
        let card = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(if narrow { space::XS } else { space::MD }))
            .h(px(if compact {
                size::ROW_DETAIL
            } else {
                size::DIALOG_FOOTER + space::XXS
            }))
            .px(px(if narrow { space::MD } else { space::LG }))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.surface))
            .when(!narrow, |d| d.child(symbol("sync", t)))
            .child(
                div()
                    .id("sync-last")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .typo(Type::BODY_STRONG)
                            .text_color(rgb(t.text_strong))
                            .truncate()
                            .child("配置同步"),
                    )
                    .when(compact, |d| d.hover_tip(status.clone(), t))
                    .when(!compact, |d| {
                        d.child(
                            div()
                                .typo(Type::CAPTION)
                                .text_color(rgb(t.muted))
                                .truncate()
                                .child(status),
                        )
                    }),
            );
        let mut actions = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::CONTROL_MD))
            .bg(rgb(t.raised))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(t.border))
            .overflow_hidden();
        for (id, glyph, label, short_label, direction) in [
            (
                "sync-get",
                "download",
                "同步到本机",
                "到本机",
                Direction::Download,
            ),
            (
                "sync-send",
                "upload",
                "同步到服务端",
                "到服务端",
                Direction::Upload,
            ),
        ] {
            actions = actions.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .h_full()
                    .flex_shrink_0()
                    .px(px(if narrow { space::SM } else { space::MD }))
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .typo(Type::BODY_SM)
                    .text_color(rgb(if enabled {
                        t.text_strong
                    } else {
                        t.text_disabled
                    }))
                    .when(direction == Direction::Upload, |d| {
                        d.border_l_1().border_color(rgb(t.border))
                    })
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.accent_bg)))
                            .active(|s| s.opacity(opacity::PRESSED))
                            .on_click(cx.listener(move |v, _, _, cx| v.open_sync(direction, cx)))
                    })
                    .when_some(hint, |d, hint| d.hover_tip(hint, t))
                    .child(icon(
                        glyph,
                        size::ICON_SM,
                        if enabled { t.accent } else { t.text_disabled },
                    ))
                    .child(if narrow { short_label } else { label }),
            );
        }
        card.child(actions)
    }

    pub(crate) fn sync_view(
        &self,
        d: &Dialog,
        w: &Wizard,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let reduced = cx.reduce_motion();
        let head = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::DIALOG_HEADER))
            .px(px(space::XL))
            .gap(px(space::MD))
            .bg(t.dialog_header_bg(false))
            .child(header_badge("sync", d.persistent, reduced, t))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .truncate()
                            .text_color(rgb(t.text_strong))
                            .child(d.title.clone()),
                    )
                    .child(route(w, t)),
            )
            .child(
                tool("sync-close", "close", "", t, false)
                    .when(!d.persistent, |b| {
                        b.on_click(cx.listener(|v, _, window, cx| v.dismiss(window, cx)))
                    })
                    .when(d.persistent, |b| {
                        b.opacity(opacity::DISABLED).cursor_default()
                    }),
            );
        let mut panel = dialog_shell("sync-dialog", d.title.clone(), SYNC_WIDTH, t)
            .h(px(SYNC_HEIGHT))
            .max_h(relative(0.90))
            .typo(Type::BODY)
            .text_color(rgb(t.text))
            .child(head)
            .child(stepper(w.step, t));
        let body = div()
            .id("sync-body")
            .track_scroll(&w.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::SM))
            .px(px(space::XL))
            .py(px(space::LG));
        panel = match w.step {
            Step::Types => panel.child(page(w.step, body.child(self.sync_types(w, cx)))),
            Step::Verify => panel.child(page(
                w.step,
                body.child(self.sync_passwords(d, w, a11y, cx)),
            )),
            Step::Preview => match w.session.as_ref() {
                Some(s) => panel.child(page(w.step, self.sync_preview(w, s, cx))),
                None => panel.child(
                    body.items_center()
                        .justify_center()
                        .gap(px(space::MD))
                        .text_color(rgb(t.muted))
                        .child(header_badge("sync", true, reduced, t))
                        .child("正在提交已确认的变更…"),
                ),
            },
            Step::Done => panel.child(page(w.step, body.child(self.sync_result_view(w, cx)))),
        };
        let error = w.error.as_deref().or_else(|| {
            w.session
                .as_ref()
                .filter(|s| !s.available())
                .map(|_| "授权已失效，请返回上一步重新验证")
        });
        let hint = match w.step {
            Step::Types if !w.can_next() => "请选择至少一种数据。",
            Step::Types => "验证后可逐条选择。只同步新增和修改的记录，保留目标端的其他数据。",
            Step::Verify => "本机主密码仅在本机验证。三项密码仅用于本次同步，授权有效期为 5 分钟。",
            Step::Preview => match w.session.as_ref() {
                Some(s) if s.preview.rows.iter().any(|r| r.action == Action::Conflict) => {
                    "未处理的冲突将保留目标端的配置。"
                }
                Some(s) if s.preview.rows.is_empty() => "请勾选要同步的记录，或返回调整数据类型。",
                Some(s) if s.preview.changes.is_empty() => "当前选择不会写入任何配置。",
                _ => "仅写入已勾选的新增和更新记录，保留目标端的其他数据。",
            },
            Step::Done if w.options.network => "同步的网络规则需要手动启动。",
            Step::Done => "可在「日志记录 → 同步记录」中查看本次同步。",
        };
        let message = error.unwrap_or(hint);
        let danger = error.is_some();
        // The slot keeps its height. Only the message cross-fades when it changes.
        let line = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(space::SM))
            .child(icon(
                if danger {
                    "alertCircle"
                } else if w.step == Step::Verify {
                    "lock"
                } else {
                    "help"
                },
                size::ICON_XS,
                if danger { t.danger } else { t.dim },
            ))
            .child(feedback_slot(Some(message), danger, t).flex_1())
            .with_animation(
                ("sync-hint", fingerprint(message, danger)),
                Animation::new(motion::duration(motion::FAST, false))
                    .with_easing(motion::ease_out_cubic),
                |el, p| el.opacity(p),
            );
        let feedback = div()
            .id("sync-feedback")
            .h(px(size::ROW))
            .flex_shrink_0()
            .px(px(space::XL))
            .flex()
            .items_center()
            .child(line)
            .when_some(error, |d, text| d.hover_tip(text.to_owned(), t));
        self.dialog_backdrop(
            d,
            panel.child(feedback).child(self.sync_footer(d, w, cx)),
            cx,
        )
    }

    fn sync_footer(&self, d: &Dialog, w: &Wizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let done = w.step == Step::Done;
        let next = match w.step {
            Step::Types => "下一步",
            Step::Verify => "验证并预览",
            Step::Preview => "确认同步",
            _ => "完成",
        };
        let enabled = !d.persistent && w.can_next();
        div()
            .h(px(size::DIALOG_FOOTER))
            .flex_shrink_0()
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .bg(rgb(t.panel_bg()))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .when(!done, |f| {
                f.child(
                    action_button("sync-cancel", "", "取消", ButtonTone::Default, t, false)
                        .when(!d.persistent, |b| {
                            b.on_click(cx.listener(|v, _, win, cx| v.dismiss(win, cx)))
                        })
                        .when(d.persistent, |b| {
                            b.opacity(opacity::DISABLED).cursor_default()
                        }),
                )
            })
            .child(div().flex_1())
            .when(matches!(w.step, Step::Verify | Step::Preview), |f| {
                f.child(
                    action_button("sync-back", "back", "上一步", ButtonTone::Default, t, false)
                        .when(!d.persistent, |b| {
                            b.on_click(cx.listener(|v, _, _, cx| v.sync_back(cx)))
                        })
                        .when(d.persistent, |b| {
                            b.opacity(opacity::DISABLED).cursor_default()
                        }),
                )
            })
            .child(
                action_button(
                    "sync-next",
                    if matches!(w.step, Step::Preview | Step::Done) {
                        "check"
                    } else {
                        ""
                    },
                    next,
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .min_w(px(88.))
                .when(enabled, |b| {
                    b.on_click(cx.listener(|v, _, _, cx| v.sync_next(cx)))
                })
                .when(d.persistent, |b| {
                    primary_progress(
                        b,
                        if w.step == Step::Verify {
                            "验证中"
                        } else {
                            "同步中"
                        },
                        t,
                        cx,
                    )
                })
                .when(!enabled && !d.persistent, |b| {
                    b.opacity(opacity::DISABLED).cursor_default()
                }),
            )
    }

    fn sync_types(&self, w: &Wizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut list = div().flex().flex_col().flex_shrink_0().gap(px(space::MD));
        for (i, (kind, glyph, title, hint, on)) in [
            (
                Kind::Profile,
                "server",
                "连接配置",
                "SSH 连接、分组和跳板机路径",
                w.options.connections,
            ),
            (
                Kind::Credential,
                "key",
                "凭证",
                "已保存的密码、私钥及口令，在目标端重新加密",
                w.options.credentials,
            ),
            (
                Kind::Network,
                "network",
                "网络规则",
                "本地转发、远程转发和 SOCKS5，同步后保持停止",
                w.options.network,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let card = div()
                .id(("sync-type", i))
                .role(Role::Button)
                .aria_label(title)
                .aria_selected(on)
                .relative()
                .h(px(TYPE_CARD))
                .flex_shrink_0()
                .px(px(space::LG))
                .flex()
                .items_center()
                .gap(px(space::LG))
                .rounded(px(radius::LG))
                .border_1()
                .cursor_pointer()
                .when(!on, |c| {
                    c.hover(move |s| s.border_color(t.row_hover_border()))
                })
                .active(|s| s.opacity(opacity::PRESSED))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.sync_edit(cx, |w| {
                        let flag = match kind {
                            Kind::Profile | Kind::Group => &mut w.options.connections,
                            Kind::Credential => &mut w.options.credentials,
                            Kind::Network => &mut w.options.network,
                        };
                        *flag = !*flag;
                    })
                }));
            let check = check_mark(("sync-type-check", i), on, t);
            list = list.child(
                card.with_spring(("sync-type-fx", i), tone(on), move |c, p| {
                    let tile = div()
                        .size(px(BADGE))
                        .flex_shrink_0()
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(rgb(mix(t.subtle, t.group_heading_border(), p)))
                        .bg(rgb(mix(t.raised, t.accent_bg, p)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph, size::ICON_MD, mix(t.icon, t.accent, p)));
                    let text = div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .typo(Type::BODY_STRONG)
                                .text_color(rgb(t.text_strong))
                                .child(title),
                        )
                        .child(
                            div()
                                .typo(Type::BODY_SM)
                                .truncate()
                                .text_color(rgb(t.muted))
                                .child(hint),
                        );
                    c.bg(rgb(mix(t.surface, t.group_heading_bg(), p)))
                        .border_color(rgb(mix(t.subtle, t.group_heading_border(), p)))
                        .child(tile)
                        .child(text)
                        .child(check)
                }),
            );
        }
        list
    }

    fn sync_passwords(&self, d: &Dialog, w: &Wizard, a11y: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let heading = |glyph: &'static str, label: &'static str, detail: Option<String>| {
            div()
                .h(px(size::FEEDBACK_LINE + space::XS))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(space::SM))
                .child(icon(glyph, size::ICON_XS, t.dim))
                .child(
                    div()
                        .flex_shrink_0()
                        .typo(Type::LABEL)
                        .text_color(rgb(t.muted))
                        .child(label),
                )
                .when_some(detail, |h, detail| {
                    h.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child(detail),
                    )
                })
        };
        let mut form = div().flex().flex_col().flex_shrink_0().gap(px(space::XXS));
        for (i, field) in d.fields.iter().enumerate() {
            match i {
                0 => form = form.child(heading("computer", "本机", None)),
                1 => {
                    form = form
                        .child(div().h(px(space::SM)).flex_shrink_0())
                        .child(heading("server", "服务端", Some(w.origin.clone())));
                }
                _ => {}
            }
            let active = d.selected == i && !d.persistent;
            let input = self
                .field_line(field, active)
                .input(("field", i), None, a11y, cx)
                .flex_1()
                .min_w_0()
                .when(!d.persistent, |b| {
                    b.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, event, _, cx| {
                            if let Some(d) = v.dialogs.last_mut() {
                                d.selected = i;
                            }
                            v.press_dialog_field(event, cx);
                        }),
                    )
                });
            form = form.child(
                div()
                    .h(px(FIELD_ROW))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .child(
                        div()
                            .w(px(FIELD_LABEL))
                            .flex_shrink_0()
                            .truncate()
                            .typo(Type::BODY_SM)
                            .text_color(rgb(if active { t.text_strong } else { t.text }))
                            .child(field.label.clone()),
                    )
                    .child(input),
            );
        }
        form
    }

    fn sync_result_view(&self, w: &Wizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let reduced = cx.reduce_motion();
        let mut body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::XS));
        let Some(h) = &w.result else {
            return body;
        };
        let mut totals = div()
            .mt(px(space::LG))
            .w_full()
            .h(px(STAT_ROW))
            .flex_shrink_0()
            .flex()
            .items_center()
            .rounded(px(radius::LG))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle));
        for (index, (name, value, ink)) in [
            ("新增", h.added, t.accent),
            ("更新", h.updated, t.text_strong),
            ("跳过", h.skipped, t.muted),
        ]
        .into_iter()
        .enumerate()
        {
            totals = totals.child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .when(index > 0, |e| e.border_l_1().border_color(rgb(t.subtle)))
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .font_features(tabular_figures())
                            .text_color(rgb(ink))
                            .child(value.to_string()),
                    )
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.muted))
                            .child(name),
                    ),
            );
        }
        // A gentle back-out pop on the success mark. Reduced motion renders it settled.
        let mark = svg()
            .path("checkCircle.svg")
            .size(px(size::ICON_LG + space::XS))
            .flex_shrink_0()
            .text_color(rgb(t.accent))
            .with_animation(
                "sync-done-mark",
                Animation::new(motion::duration(motion::SLOW, reduced)).with_easing(|x| {
                    let x = x.clamp(0., 1.) - 1.;
                    1. + 2.2 * x * x * x + 1.2 * x * x
                }),
                |s, p| {
                    let k = 0.6 + 0.4 * p;
                    s.with_transformation(Transformation::scale(size(k, k)))
                },
            );
        body = body
            .child(
                div()
                    .size(px(RESULT_MARK))
                    .mb(px(space::SM))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(mark),
            )
            .child(
                div()
                    .typo(Type::TITLE)
                    .text_color(rgb(t.text_strong))
                    .child(if h.added + h.updated == 0 {
                        "没有需要写入的变更"
                    } else {
                        "配置同步完成"
                    }),
            )
            .child(
                div()
                    .typo(Type::CAPTION)
                    .font_features(tabular_figures())
                    .text_color(rgb(t.muted))
                    .child(timestamp(h.time)),
            )
            .child(totals);
        body
    }
}
