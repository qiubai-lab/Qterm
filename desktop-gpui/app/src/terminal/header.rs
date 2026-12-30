//! Shared geometry for interactive terminals and outgoing workspace frames.
use crate::{
    design::{self, Header, Type, Typography, radius, size, space},
    theme::{Theme, mono, tabular_figures},
    ui::icon,
    workbench::Environment,
};
use gpui::{prelude::*, *};
use qterm_runtime::Phase;

/// Freeze responsive decisions at the terminal's allocated width. The smaller
/// presentation layer must never trigger a different set of labels or actions.
pub(crate) struct Heading {
    pub width: f32,
    pub layout: Header,
    pub active: bool,
    pub label: String,
    endpoint: String,
    ssh: bool,
    ready: bool,
    status_dot: u32,
    protocol_ready: bool,
    history_free: bool,
}

impl Heading {
    pub fn new(
        env: &Environment,
        id: &str,
        profile: &Option<String>,
        active: bool,
        phase: &Phase,
        has_directory: bool,
        t: Theme,
    ) -> Self {
        let pane = env.panes.get(id);
        let width = pane
            .and_then(|p| p.grid)
            .map_or(320., |g| f32::from(g.bounds.size.width))
            + 2. * design::TERMINAL_PADDING;
        let status_dot = match phase {
            Phase::Ready => 0x59d8bd,
            Phase::Connecting(_) | Phase::Verify(_) => 0xe7b65e,
            Phase::Failed(_) => t.danger,
            Phase::Closed => t.dim,
        };
        let endpoint = match profile {
            Some(pid) => env
                .profiles
                .iter()
                .find(|p| p.id().as_str() == pid)
                .map(|p| format!("{}@{}:{}", p.username(), p.host(), p.port()))
                .unwrap_or_else(|| "SSH".to_owned()),
            None if env.remote.is_some() => "服务器".to_owned(),
            None => "本机".to_owned(),
        };
        Self {
            width,
            layout: Header::new(width),
            active,
            label: env.label(profile),
            endpoint,
            ssh: profile.is_some(),
            ready: *phase == Phase::Ready,
            status_dot,
            protocol_ready: !env.settings.terminal.remote_shell_integration_enabled
                || has_directory,
            history_free: env.settings.terminal.history_free_bash_enabled,
        }
    }

    pub fn bar(&self, t: Theme) -> Div {
        div()
            .h(px(design::HEADER_HEIGHT))
            .pl(px(space::MD))
            .pr(px(size::BLOCK_HEADER_END_PADDING))
            .bg(t.block_header_background(self.active))
            .border_b_1()
            .border_color(rgb(if self.active {
                t.block_header_active_border
            } else {
                t.subtle
            }))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(5.))
            .child(
                div()
                    .size(px(space::SM))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(rgb(self.status_dot)),
            )
    }

    pub fn connection(&self, t: Theme) -> Div {
        let ink = if self.active {
            t.selection_marker
        } else {
            t.text
        };
        div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .h(px(size::CONTROL_XS + space::XXS))
            .px(px(space::XS))
            .rounded(px(radius::SM))
            .min_w_0()
            .max_w(px(if self.layout.compact {
                (self.width - 90. - size::CONTROL_SM).clamp(52., 190.)
            } else {
                (self.width - 235. - size::CONTROL_SM).clamp(53., 190.)
            }))
            .overflow_hidden()
            .child(icon(
                if self.ssh { "connect" } else { "terminal" },
                size::ICON_XS,
                ink,
            ))
            .child(
                div()
                    .typo(Type::BODY_SM.weight(FontWeight::SEMIBOLD))
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(ink))
                    .child(self.label.clone()),
            )
    }

    pub fn metadata(&self) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .min_w_0()
            .flex_1()
            .overflow_hidden()
    }

    pub fn endpoint(&self, t: Theme) -> Option<Div> {
        if self.width < 260. {
            return None;
        }
        let highlighted = self.ssh && self.active && self.ready;
        let text = div()
            .min_w_0()
            .truncate()
            .font_family(mono())
            .font_features(tabular_figures())
            .typo(Type::CAPTION)
            .text_color(rgb(if highlighted {
                t.block_active_endpoint_text
            } else {
                t.dim
            }))
            .child(self.endpoint.clone());
        Some(if self.ssh {
            div()
                .h(px(size::CONTROL_XS))
                .px(px(5.))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(if highlighted {
                    rgb(t.subtle).into()
                } else {
                    transparent_black()
                })
                .flex()
                .items_center()
                .max_w(px(178.))
                .min_w_0()
                .child(text)
        } else {
            text.max_w(px(170.))
        })
    }

    fn badge() -> Div {
        div()
            .flex_shrink_0()
            .h(px(Type::CAPTION.line))
            .px(px(space::XS))
            .rounded(px(radius::XS))
            .border_1()
            .flex()
            .items_center()
            .font_family(mono())
            .typo(Type::MICRO)
    }

    pub fn protocol(&self, t: Theme) -> Option<Div> {
        (self.layout.show_protocol && self.ready).then(|| {
            let ready = self.protocol_ready;
            Self::badge()
                .border_color(rgb(if ready {
                    t.osc_tag_border(self.active)
                } else {
                    t.border
                }))
                .when(ready && self.active, |d| d.bg(rgb(t.selection_surface)))
                .text_color(rgb(if ready {
                    t.osc_tag_text(self.active)
                } else {
                    t.dim
                }))
                .child("OSC")
        })
    }

    pub fn history(&self, t: Theme) -> Option<Div> {
        (self.history_free && self.width >= 470.).then(|| {
            Self::badge()
                .border_color(rgb(t.border))
                .text_color(rgb(t.warning))
                .child("NOHIST")
        })
    }

    pub fn snapshot(&self, t: Theme) -> Div {
        self.bar(t)
            .child(self.connection(t))
            .child(
                self.metadata()
                    .children(self.endpoint(t))
                    .children(self.protocol(t))
                    .children(self.history(t)),
            )
            .child(super::actions::snapshot_actions(self.layout.compact, t))
    }
}
