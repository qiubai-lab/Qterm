//! The sidebar is always painted as an overlay. Docking reserves its full
//! width in one layout pass, so a slide never sends intermediate PTY sizes.
use super::*;
use crate::{
    theme::Theme,
    ui::{HoverTipExt, transition},
    workspace::drag::Item,
};
use qterm_core::domain::workspace::LayoutNode;

const CRUMB_EXIT_MS: f32 = 105.;
const CRUMB_ENTER_MS: f32 = 155.;
const CRUMB_EXIT_STAGGER: f32 = 35.;
const CRUMB_ENTER_STAGGER: f32 = 45.;
const CRUMB_SLIDE_PX: f32 = 7.;
const CRUMB_WIDTH_SPRING: SpringConfig = SpringConfig::new(380.0, 36.0, 1.0);
const CRUMB_WIDTH_EPSILON: f32 = 0.15;
/// Critically-damped spring for smooth docked sidebar expand/collapse (~210ms settle).
const SIDEBAR_DOCK_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
const SIDEBAR_DOCK_EPSILON: f32 = 0.25;

#[derive(Default)]
struct CrumbSlot {
    current: Option<String>,
    previous: Option<String>,
    changed_at: Option<Instant>,
    exit_delay_ms: f32,
    enter_delay_ms: f32,
    target_width: f32,
    width: SpringState,
}

#[derive(Default)]
struct BreadcrumbMotion {
    slots: [CrumbSlot; 3],
    initialized: bool,
    updated: Option<Instant>,
}

struct CrumbRun<'a> {
    text: &'a str,
    dy: f32,
    opacity: f32,
}

impl BreadcrumbMotion {
    fn update(
        &mut self,
        next: [Option<String>; 3],
        widths: [f32; 3],
        snap: bool,
        now: Instant,
    ) -> bool {
        let dt = self.updated.replace(now).map_or(0.0, |prev| {
            now.saturating_duration_since(prev)
                .as_secs_f32()
                .min(1. / 30.)
        });
        if !self.initialized || snap {
            for i in 0..3 {
                self.slots[i] = CrumbSlot {
                    current: next[i].clone(),
                    previous: None,
                    changed_at: None,
                    exit_delay_ms: 0.,
                    enter_delay_ms: 0.,
                    target_width: widths[i],
                    width: SpringState {
                        position: widths[i],
                        velocity: 0.,
                    },
                };
            }
            self.initialized = true;
            self.updated = None;
            return false;
        }

        let changed: Vec<usize> = (0..3)
            .filter(|&i| self.slots[i].current != next[i])
            .collect();
        if !changed.is_empty() {
            let count = changed.len();
            let enter_base = (count - 1) as f32 * CRUMB_EXIT_STAGGER + CRUMB_EXIT_MS * 0.55;
            for (order, &idx) in changed.iter().enumerate() {
                let exit_order = (count - 1 - order) as f32;
                let slot = &mut self.slots[idx];
                slot.previous = slot.current.take();
                slot.current = next[idx].clone();
                slot.changed_at = Some(now);
                slot.exit_delay_ms = exit_order * CRUMB_EXIT_STAGGER;
                slot.enter_delay_ms = enter_base + order as f32 * CRUMB_ENTER_STAGGER;
                slot.target_width = widths[idx];
            }
        } else {
            for (i, slot) in self.slots.iter_mut().enumerate() {
                slot.target_width = widths[i];
            }
        }

        let mut moving = false;
        for slot in &mut self.slots {
            let desired_width = if let Some(start) = slot.changed_at {
                let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.;
                let end = slot.enter_delay_ms + CRUMB_ENTER_MS;
                if elapsed >= end {
                    slot.previous = None;
                    slot.changed_at = None;
                    slot.target_width
                } else {
                    moving = true;
                    if elapsed < slot.enter_delay_ms * 0.85 {
                        slot.width.position
                    } else {
                        slot.target_width
                    }
                }
            } else {
                slot.target_width
            };

            slot.width = CRUMB_WIDTH_SPRING.step(slot.width, desired_width, dt);
            if CRUMB_WIDTH_SPRING.is_settled(slot.width, desired_width, CRUMB_WIDTH_EPSILON) {
                slot.width = SpringState {
                    position: desired_width,
                    velocity: 0.,
                };
            } else {
                moving = true;
            }
        }

        if !moving {
            self.updated = None;
        }
        moving
    }

    fn slot_visual(
        &self,
        index: usize,
        now: Instant,
    ) -> (Option<CrumbRun<'_>>, Option<CrumbRun<'_>>) {
        let slot = &self.slots[index];
        let Some(start) = slot.changed_at else {
            return (
                None,
                slot.current.as_deref().map(|text| CrumbRun {
                    text,
                    dy: 0.,
                    opacity: 1.,
                }),
            );
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.;
        let exiting = slot.previous.as_deref().and_then(|text| {
            let t = ((elapsed - slot.exit_delay_ms) / CRUMB_EXIT_MS).clamp(0., 1.);
            if t >= 1. {
                None
            } else {
                let e = crate::design::motion::ease_in_cubic(t);
                Some(CrumbRun {
                    text,
                    dy: -e * CRUMB_SLIDE_PX,
                    opacity: 1. - e,
                })
            }
        });
        let entering = slot.current.as_deref().map(|text| {
            let t = ((elapsed - slot.enter_delay_ms) / CRUMB_ENTER_MS).clamp(0., 1.);
            if t <= 0. {
                CrumbRun {
                    text,
                    dy: CRUMB_SLIDE_PX,
                    opacity: 0.,
                }
            } else {
                let e = crate::design::motion::ease_out_cubic(t);
                CrumbRun {
                    text,
                    dy: (1. - e) * CRUMB_SLIDE_PX,
                    opacity: e,
                }
            }
        });
        (exiting, entering)
    }
}

#[derive(Default)]
pub(super) struct Sidebar {
    narrow: bool,
    folded: bool,
    pub(super) drawer: bool,
    motion: transition::Transition,
    dock_inset: SpringState,
    dock_initialized: bool,
    dock_updated: Option<Instant>,
    dock_moving: bool,
    crumb: BreadcrumbMotion,
    scroll_reveal: crate::ui::ScrollReveal,
    dismiss: Option<Task<()>>,
}

impl Sidebar {
    fn step_dock(&mut self, target: f32, snap: bool, now: Instant) -> (f32, bool) {
        let dt = self.dock_updated.replace(now).map_or(0.0, |prev| {
            now.saturating_duration_since(prev)
                .as_secs_f32()
                .min(1. / 30.)
        });
        if !self.dock_initialized || snap {
            self.dock_inset = SpringState {
                position: target,
                velocity: 0.,
            };
            self.dock_initialized = true;
            self.dock_updated = None;
            self.dock_moving = false;
            return (target, false);
        }
        self.dock_inset = SIDEBAR_DOCK_SPRING.step(self.dock_inset, target, dt);
        if SIDEBAR_DOCK_SPRING.is_settled(self.dock_inset, target, SIDEBAR_DOCK_EPSILON) {
            self.dock_inset = SpringState {
                position: target,
                velocity: 0.,
            };
            self.dock_updated = None;
            self.dock_moving = false;
            (target, false)
        } else {
            self.dock_moving = true;
            (
                self.dock_inset.position.clamp(0., size::WORKSPACE_SIDEBAR),
                true,
            )
        }
    }
}

impl TabUi {
    pub(crate) fn is_sidebar(&self) -> bool {
        self.layout == WorkspaceTabLayout::Sidebar
    }

    pub(crate) fn sidebar_visible(&self) -> bool {
        self.is_sidebar()
            && if self.sidebar.narrow {
                self.sidebar.drawer
            } else {
                !self.sidebar.folded
            }
    }

    pub(crate) fn sidebar_inset(&self) -> f32 {
        if self.sidebar_visible() && !self.sidebar.narrow {
            size::WORKSPACE_SIDEBAR
        } else {
            0.
        }
    }

    pub(crate) fn sidebar_visual_inset(&self) -> f32 {
        if !self.is_sidebar() || self.sidebar.narrow {
            return 0.;
        }
        if self.sidebar.dock_initialized {
            self.sidebar
                .dock_inset
                .position
                .clamp(0., size::WORKSPACE_SIDEBAR)
        } else {
            self.sidebar_inset()
        }
    }

    pub(crate) fn sidebar_animating(&self) -> bool {
        self.is_sidebar() && !self.sidebar.narrow && self.sidebar.dock_moving
    }

    pub(crate) fn dismiss_drawer(&mut self) -> bool {
        self.sidebar.dismiss = None;
        if !self.sidebar.drawer {
            return false;
        }
        self.hover = None;
        self.sidebar.drawer = false;
        true
    }

    fn toggle_sidebar(&mut self) {
        self.cancel_drag();
        self.hover = None;
        self.sidebar.dismiss = None;
        if self.sidebar.narrow {
            self.sidebar.drawer = !self.sidebar.drawer;
        } else {
            self.sidebar.folded = !self.sidebar.folded;
        }
        self.extent = 0.;
    }

    fn configure_sidebar(&mut self, layout: WorkspaceTabLayout, width: f32) {
        let narrow = layout == WorkspaceTabLayout::Sidebar
            && width < size::MAIN_MIN_WIDTH + size::WORKSPACE_SIDEBAR;
        if self.layout != layout || self.sidebar.narrow != narrow {
            self.cancel_drag();
            self.dismiss_drawer();
            if self.layout != layout {
                self.sidebar = Sidebar::default();
                self.layout = layout;
                self.offset = 0.;
                self.extent = 0.;
                self.hover = None;
                self.motion = deck::Motion::default();
            }
            // A dock becoming a drawer should not briefly dim the whole stage.
            if narrow {
                self.sidebar.motion = transition::Transition::default();
            }
            self.sidebar.dock_initialized = false;
            self.sidebar.dock_updated = None;
            self.sidebar.dock_moving = false;
            self.sidebar.narrow = narrow;
        }
        if self.is_sidebar() && self.editing() {
            self.sidebar.dismiss = None;
            self.sidebar.drawer = narrow;
            self.sidebar.folded = false;
        }
    }
}

impl Workbench {
    // A second press must still reach the row to start inline rename.
    pub(super) fn defer_drawer_dismiss(&mut self, cx: &mut Context<Self>) {
        if self.tab_ui.sidebar.drawer {
            self.tab_ui.sidebar.dismiss = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(400))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    if !v.tab_ui.editing()
                        && !v.tab_ui.pressed()
                        && v.popover.is_none()
                        && v.dialogs.is_empty()
                    {
                        v.tab_ui.hover = None;
                        v.tab_ui.sidebar.drawer = false;
                        cx.notify();
                    }
                });
            }));
        }
    }

    pub(crate) fn workspace_sidebar(
        &mut self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.tab_ui
            .configure_sidebar(self.app_settings.workspace.layout, viewport.width.into());
        if !self.tab_ui.is_sidebar() {
            return None;
        }
        let open = self.tab_ui.sidebar_visible();
        let overlay = self.tab_ui.sidebar.narrow;
        let (panel_left, panel_opacity, moving, shade_opacity, apply_frame) = if overlay {
            let Some(frame) =
                self.tab_ui
                    .sidebar
                    .motion
                    .frame(open, transition::DRAWER, cx.reduce_motion())
            else {
                self.sync_tabs(self.tab_keys(), 0.);
                return None;
            };
            (
                -frame.offset,
                frame.opacity,
                frame.moving,
                Some(frame.opacity),
                Some(frame),
            )
        } else {
            let target = if open { size::WORKSPACE_SIDEBAR } else { 0. };
            let (visual_inset, moving) =
                self.tab_ui
                    .sidebar
                    .step_dock(target, cx.reduce_motion(), Instant::now());
            // The final animation frame clears dock_moving and lets the PTY
            // resize. Keep scheduling frames even below half a pixel.
            if !moving && !open {
                self.sync_tabs(self.tab_keys(), 0.);
                return None;
            }
            let progress = (visual_inset / size::WORKSPACE_SIDEBAR).clamp(0., 1.);
            (
                visual_inset - size::WORKSPACE_SIDEBAR,
                0.45 + 0.55 * progress,
                moving,
                None,
                None,
            )
        };
        let t = self.theme();
        let total = self.tab_keys().len();
        let list_height = f32::from(viewport.height) - size::TITLEBAR - size::ROW_DETAIL;
        let panel = div()
            .id("workspace-sidebar")
            .absolute()
            .left(px(panel_left))
            .top_0()
            .bottom_0()
            .w(px(size::WORKSPACE_SIDEBAR))
            .flex()
            .flex_col()
            .overflow_hidden()
            .occlude()
            .opacity(panel_opacity)
            .bg(t.sidebar_bg())
            .when(overlay || t.high_contrast, |d| {
                d.border_r_1().border_color(rgb(t.subtle))
            })
            .when(overlay, |d| d.shadow(t.floating_shadow()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(size::ROW_DETAIL))
                    .flex_shrink_0()
                    .pl(px(space::XL))
                    .pr(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .child(
                                div()
                                    .typo(Type::LABEL)
                                    .text_color(rgb(t.muted))
                                    .child("工作区"),
                            )
                            .child(
                                div()
                                    .h(px(18.))
                                    .min_w(px(20.))
                                    .px(px(space::XS))
                                    .rounded_full()
                                    .bg(t.sidebar_hover_pill_bg())
                                    .border_1()
                                    .border_color(rgb(t.subtle))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .typo(Type::MICRO)
                                    .font_features(tabular_figures())
                                    .text_color(rgb(t.dim))
                                    .child(total.to_string()),
                            ),
                    )
                    .child(self.add_tab_button(cx)),
            )
            .child(self.workspace_tabs(list_height, cx));
        let mut layer = div().absolute().inset_0();
        if let Some(opacity) = shade_opacity {
            let mut shade = div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.scrim_bg())
                .opacity(opacity);
            for button in [MouseButton::Left, MouseButton::Right] {
                shade = shade.on_mouse_down(
                    button,
                    cx.listener(|v, _, _, cx| {
                        v.tab_ui.dismiss_drawer();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                );
            }
            layer = layer.child(shade);
        }
        if let Some(frame) = apply_frame {
            layer = layer.child(frame.apply(panel));
        } else {
            if moving {
                layer = layer.child(
                    canvas(
                        |_, window, _| window.request_animation_frame(),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );
            }
            layer = layer.child(panel);
        }
        Some(layer.into_any_element())
    }

    fn focused_connection_label(&self) -> Option<String> {
        if self.env.locked {
            return None;
        }
        let node = model::block(&self.env.doc);
        let profile = crate::panels::binding(node).0;
        if profile.is_some() {
            return Some(self.env.label(&profile));
        }
        let remote = self.env.remote.is_some();
        let label = match node {
            LayoutNode::Terminal { .. } | LayoutNode::Split { .. } => self.env.label(&None),
            LayoutNode::Files { .. } => if remote {
                "服务器文件"
            } else {
                "本机文件"
            }
            .into(),
            LayoutNode::Git { .. } => if remote {
                "服务器仓库"
            } else {
                "本机仓库"
            }
            .into(),
            LayoutNode::Network { .. } => if remote {
                "服务器网络"
            } else {
                "本机网络"
            }
            .into(),
            LayoutNode::Web { .. } => "网页".into(),
        };
        Some(label)
    }

    pub(crate) fn sidebar_title(
        &mut self,
        available: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let reduced = cx.reduce_motion();
        let open = self.tab_ui.sidebar_visible();
        let label = if open {
            "收起工作区侧栏"
        } else {
            "展开工作区侧栏"
        };
        let show_origin = available >= size::WORKSPACE_SIDEBAR;
        let origin = show_origin.then(|| self.env_display_name(&self.env));
        let name = self.pending_tab().map_or_else(
            || model::current(&self.env.doc).name.clone(),
            |w| w.name.clone(),
        );
        let focused = self.focused_connection_label();
        let has_focused = focused.is_some();
        let measure = |text: &str, weight: FontWeight, window: &Window| -> f32 {
            let mut font = crate::theme::ui_font();
            font.weight = weight;
            let run = TextRun {
                len: text.len(),
                font,
                color: Hsla::transparent_black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let w: f32 = window
                .text_system()
                .shape_line(
                    SharedString::from(text.to_owned()),
                    px(Type::BODY_SM.size),
                    &[run],
                    None,
                )
                .width
                .into();
            w.ceil().min(size::WORKSPACE_SIDEBAR)
        };
        let sep_w = measure("/", FontWeight::NORMAL, window);
        let widths = [
            origin
                .as_deref()
                .map_or(0., |s| measure(s, FontWeight::NORMAL, window)),
            measure(
                &name,
                if has_focused {
                    FontWeight::NORMAL
                } else {
                    FontWeight::MEDIUM
                },
                window,
            ),
            focused
                .as_deref()
                .map_or(0., |s| measure(s, FontWeight::MEDIUM, window)),
        ];
        let now = Instant::now();
        let moving =
            self.tab_ui
                .sidebar
                .crumb
                .update([origin, Some(name), focused], widths, reduced, now);

        let toggle = div()
            .id("workspace-sidebar-toggle")
            .role(Role::Button)
            .aria_label(label)
            .aria_toggled(open.into())
            .hover_tip(label, t)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(size::TAB))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(icon(
                "workspace",
                size::ICON_MD,
                if open { t.text } else { t.icon },
            ))
            .on_click(cx.listener(|v, _, _, cx| {
                v.tab_ui.toggle_sidebar();
                cx.notify();
            }))
            .on_drag_move::<Item>(cx.listener(|v, e: &DragMoveEvent<Item>, _, cx| {
                if !v.tab_ui.sidebar_visible() && e.bounds.contains(&e.event.position) {
                    v.tab_ui.toggle_sidebar();
                    cx.notify();
                }
            }));

        let max_crumb = (available - size::TAB - space::XS).max(0.);
        let mut crumb = div()
            .id("workspace-breadcrumb")
            .relative()
            .h(px(size::TAB))
            .w(px(max_crumb))
            .overflow_hidden();
        if moving {
            crumb = crumb.child(
                canvas(
                    |_, window, _| window.request_animation_frame(),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }

        let mut x = space::SM;
        let mut placed_any = false;
        for i in 0..3 {
            let (exiting, entering) = self.tab_ui.sidebar.crumb.slot_visual(i, now);
            let slot_w = self.tab_ui.sidebar.crumb.slots[i].width.position;
            if exiting.is_none() && entering.is_none() {
                continue;
            }
            if placed_any {
                crumb = crumb.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top_0()
                        .h(px(size::TAB))
                        .flex()
                        .items_center()
                        .typo(Type::BODY_SM)
                        .text_color(rgb(t.dim))
                        .child("/"),
                );
                x += sep_w + space::MD;
            }
            let emphasized = (i == 2) || (i == 1 && !has_focused);
            let ink = if emphasized { t.text_strong } else { t.muted };
            let role = Type::BODY_SM.weight(if emphasized {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            });
            let mut slot_el = div()
                .absolute()
                .left(px(x))
                .top_0()
                .h(px(size::TAB))
                .w(px(size::WORKSPACE_SIDEBAR))
                .overflow_hidden();
            if let Some(run) = exiting {
                slot_el = slot_el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(run.dy))
                        .h(px(size::TAB))
                        .max_w(px(size::WORKSPACE_SIDEBAR))
                        .flex()
                        .items_center()
                        .truncate()
                        .typo(role)
                        .text_color(rgb(ink))
                        .opacity(run.opacity)
                        .child(run.text.to_owned()),
                );
            }
            if let Some(run) = entering {
                slot_el = slot_el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(run.dy))
                        .h(px(size::TAB))
                        .max_w(px(size::WORKSPACE_SIDEBAR))
                        .flex()
                        .items_center()
                        .truncate()
                        .typo(role)
                        .text_color(rgb(ink))
                        .opacity(run.opacity)
                        .child(run.text.to_owned()),
                );
            }
            crumb = crumb.child(slot_el);
            x += slot_w + space::MD;
            placed_any = true;
        }

        let drag_crumb = crate::platform::window::titlebar_drag_region()
            .flex()
            .items_center()
            .w(px(max_crumb))
            .overflow_hidden()
            .child(crumb);

        div()
            .flex()
            .items_center()
            .h_full()
            .gap(px(space::XS))
            .flex_shrink_0()
            .max_w(px(available.max(size::TAB)))
            .children(self.guide_anchor("workspaces", true))
            .child(toggle)
            .child(drag_crumb)
            .into_any_element()
    }
}

pub(super) const RAIL_X: f32 = 21.5;
pub(super) const ROW_LEFT: f32 = 32.;
pub(super) const ROW_RIGHT: f32 = 10.;

pub(super) fn group(
    title: &str,
    status: &'static str,
    glyph: &'static str,
    color: Option<u32>,
    top: f32,
    t: Theme,
) -> Div {
    let (glyph, ink) = match glyph {
        "workspace" => ("computer", t.accent),
        "lock" => ("lock", t.warning),
        _ => (glyph, t.signature),
    };
    div()
        .absolute()
        .top(px(top))
        .left(px(ROW_RIGHT))
        .right(px(ROW_RIGHT))
        .h(px(size::WORKSPACE_GROUP))
        .pl(px(space::XXS))
        .pr(px(space::XS))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(space::MD))
        .typo(Type::LABEL)
        .text_color(rgb(t.text))
        .child(
            div()
                .size(px(size::CONTROL_XS))
                .rounded(px(radius::MD))
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.subtle))
                .shadow(t.sidebar_panel_shadow())
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(glyph, 11., color.unwrap_or(ink))),
        )
        .child(div().flex_1().min_w_0().truncate().child(title.to_owned()))
        .child(
            div()
                .flex_shrink_0()
                .typo(Type::CAPTION)
                .text_color(rgb(t.dim))
                .child(status),
        )
}

pub(super) fn group_rail(top: f32, bottom: f32, t: Theme) -> Div {
    let start = top + space::XS;
    let height = (bottom - top - 2. * space::XS).max(0.);
    div()
        .absolute()
        .left(px(RAIL_X))
        .top(px(start))
        .w(px(1.))
        .h(px(height))
        .rounded_full()
        .bg(t.sidebar_rail_line())
}

pub(super) fn hover_layers(y: f32, opacity: f32, t: Theme) -> Div {
    div()
        .absolute()
        .inset_0()
        .opacity(opacity)
        .child(
            div()
                .absolute()
                .left(px(ROW_LEFT))
                .right(px(ROW_RIGHT))
                .top(px(y))
                .h(px(size::WORKSPACE_ROW))
                .rounded(px(radius::LG))
                .bg(t.sidebar_hover_pill_bg())
                .border_1()
                .border_color(t.sidebar_hover_pill_border()),
        )
        .child(
            div()
                .absolute()
                .left(px(RAIL_X - 0.5))
                .top(px(y + space::LG))
                .w(px(2.))
                .h(px(size::CONTROL_XS))
                .rounded_full()
                .bg(t.sidebar_hover_rail()),
        )
}

pub(super) fn active_layers(y: f32, height: f32, t: Theme) -> Div {
    let rail_inset = 10.;
    let rail_h = (height - 2. * rail_inset).max(16.);
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .left(px(ROW_LEFT))
                .right(px(ROW_RIGHT))
                .top(px(y))
                .h(px(height))
                .rounded(px(radius::LG))
                .bg(t.sidebar_active_pill_bg())
                .border_1()
                .border_color(t.sidebar_active_pill_border())
                .shadow(t.sidebar_active_row_shadow()),
        )
        .child(
            div()
                .absolute()
                .left(px(RAIL_X - 0.5))
                .top(px(y + rail_inset))
                .w(px(2.))
                .h(px(rail_h))
                .rounded_full()
                .bg(rgb(t.selection_marker))
                .shadow(t.sidebar_active_rail_shadow()),
        )
}

pub(super) fn summary(nodes: &[&LayoutNode]) -> String {
    let mut counts = [0; 5];
    for node in nodes {
        let index = match node {
            LayoutNode::Terminal { .. } => 0,
            LayoutNode::Files { .. } => 1,
            LayoutNode::Git { .. } => 2,
            LayoutNode::Network { .. } => 3,
            LayoutNode::Web { .. } => 4,
            LayoutNode::Split { .. } => continue,
        };
        counts[index] += 1;
    }
    counts
        .into_iter()
        .zip(["终端", "文件管理", "Git", "网络", "网页"])
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| {
            if count > 1 || label == "终端" {
                format!("{count} 个{label}")
            } else {
                label.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn leaf_count(nodes: &[&LayoutNode]) -> usize {
    nodes
        .iter()
        .filter(|node| !matches!(node, LayoutNode::Split { .. }))
        .count()
}

impl Workbench {
    pub(super) fn reveal_sidebar_scrollbar(&mut self, cx: &mut Context<Self>) {
        let seq = self.tab_ui.sidebar.scroll_reveal.trigger();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(
                    crate::design::motion::SCROLLBAR_HOLD,
                ))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.tab_ui.sidebar.scroll_reveal.seq == seq {
                    v.tab_ui.sidebar.scroll_reveal.visible = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn sidebar_scrollbar(
        &self,
        row: Stateful<Div>,
        viewport: f32,
        max: f32,
        offset: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if max <= 0. {
            return row.into_any_element();
        }
        let view = cx.weak_entity();
        let metrics = crate::ui::ScrollMetrics::Pixels {
            range: max,
            offset,
            seek: std::rc::Rc::new(move |position, cx| {
                let _ = view.update(cx, |v, cx| {
                    if v.tab_ui.sidebar_visible() && v.tab_ui.extent == viewport {
                        v.tab_ui.offset = position;
                        v.tab_ui.motion.snap_scroll(position);
                        cx.notify();
                    }
                });
            }),
        };
        row.child(crate::ui::overlay_scrollbar(
            "workspace-list-scroll",
            metrics,
            self.tab_ui.sidebar.scroll_reveal,
            self.theme(),
        ))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TabKey, TabUi,
        WorkspaceTabLayout::{Sidebar, Top},
        model, size, summary,
    };
    use gpui::{point, px};
    use qterm_core::domain::workspace::LayoutNode;
    use uuid::Uuid;

    #[test]
    fn dock_drawer_and_fold_reserve_width_only_when_needed() {
        let mut ui = TabUi::default();
        let threshold = size::MAIN_MIN_WIDTH + size::WORKSPACE_SIDEBAR;
        ui.configure_sidebar(Top, threshold);
        assert_eq!(ui.sidebar_inset(), 0.);
        ui.configure_sidebar(Sidebar, threshold);
        assert_eq!(ui.sidebar_inset(), size::WORKSPACE_SIDEBAR);
        ui.configure_sidebar(Sidebar, threshold - 1.);
        assert!(!ui.sidebar_visible());
        ui.toggle_sidebar();
        assert!(ui.sidebar_visible());
        assert_eq!(ui.sidebar_inset(), 0.);
        assert!(ui.dismiss_drawer());
        assert!(!ui.dismiss_drawer());
        ui.configure_sidebar(Sidebar, threshold);
        assert_eq!(ui.sidebar_inset(), size::WORKSPACE_SIDEBAR);
        ui.toggle_sidebar();
        ui.configure_sidebar(Sidebar, threshold - 1.);
        ui.configure_sidebar(Sidebar, threshold);
        assert!(!ui.sidebar_visible());
        ui.configure_sidebar(Top, threshold);
        ui.configure_sidebar(Sidebar, threshold);
        assert!(ui.sidebar_visible());
    }

    #[test]
    fn layout_change_cancels_reorder_and_keeps_window_pin() {
        let mut ui = TabUi {
            pinned: true,
            ..Default::default()
        };
        let env = Uuid::new_v4();
        ui.keys = ["one", "two"]
            .map(|id| TabKey { env, id: id.into() })
            .to_vec();
        ui.configure_sidebar(Sidebar, 900.);
        let key = ui.keys[0].clone();
        ui.press(&key, point(px(24.), px(123.)), size::WORKSPACE_GROUP);
        let drag = ui.drag.as_mut().unwrap();
        drag.track(124.);
        assert!(drag.position.is_none());
        drag.track(163.);
        assert_eq!(drag.position, Some(size::WORKSPACE_GROUP + 40.));
        ui.configure_sidebar(Top, 900.);
        assert!(ui.pinned && !ui.pressed());
        assert_eq!(ui.offset, 0.);
    }

    #[test]
    fn breadcrumb_cascades_only_changed_levels_and_slides_widths() {
        use super::BreadcrumbMotion;
        use std::time::{Duration, Instant};

        let mut motion = BreadcrumbMotion::default();
        let mut now = Instant::now();
        let initial = [
            Some("本机".to_owned()),
            Some("工作区-1".to_owned()),
            Some("本地终端".to_owned()),
        ];
        assert!(!motion.update(initial.clone(), [30., 60., 56.], false, now));

        // Switch workspace & focused connection while keeping origin unchanged.
        let next = [
            Some("本机".to_owned()),
            Some("前端联调工作区".to_owned()),
            Some("本机文件".to_owned()),
        ];
        now += Duration::from_millis(16);
        assert!(motion.update(next.clone(), [30., 110., 56.], false, now));
        // Origin must stay completely still (no previous exiting text).
        assert!(motion.slots[0].previous.is_none());
        // Leaf exits before parent, and parent enters before leaf.
        assert!(motion.slots[2].exit_delay_ms < motion.slots[1].exit_delay_ms);
        assert!(motion.slots[1].enter_delay_ms < motion.slots[2].enter_delay_ms);

        // Advance until everything settles; width spring must converge smoothly.
        for _ in 0..60 {
            now += Duration::from_millis(16);
            if !motion.update(next.clone(), [30., 110., 56.], false, now) {
                break;
            }
        }
        assert!(motion.slots[1].previous.is_none());
        assert_eq!(motion.slots[1].width.position, 110.);

        // Reduced motion snaps immediately.
        assert!(!motion.update(initial, [30., 60., 56.], true, now));
        assert!(motion.slots[1].previous.is_none());
        assert_eq!(motion.slots[1].width.position, 60.);
    }

    #[test]
    fn summary_groups_panels_without_listing_paths_or_profiles() {
        let shell = model::terminal(Some("secret".into()), Some("/tmp".into()));
        let files = LayoutNode::Files {
            block_id: "files".into(),
            path: "secret".into(),
            profile_id: None,
        };
        assert_eq!(summary(&[&files, &shell, &shell]), "2 个终端 · 文件管理");
    }
}
