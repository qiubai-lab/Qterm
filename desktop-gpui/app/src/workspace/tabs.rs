mod deck;
mod sidebar;
mod view;

use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    dialogs::{Dialog, Field},
    servers::workspaces::{Group, Summary},
    theme::{mono, tabular_figures},
    ui::{ButtonTone, action_button, icon, tool},
    workbench::{Environment, Workbench},
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_client::Access;
use qterm_core::domain::workspace::Workspace;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceTabLayout {
    Sidebar,
    #[default]
    #[serde(other)]
    Top,
}

pub struct OriginOption {
    pub env_id: Uuid,
    pub title: String,
    pub subtitle: String,
    pub status: &'static str,
    pub is_remote: bool,
    icon_color: Option<u32>,
    pub count: usize,
    pub available: bool,
    pub reason: Option<&'static str>,
}

pub struct OriginPicker {
    pub options: Vec<OriginOption>,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TabKey {
    env: Uuid,
    id: String,
}

enum TabRow<'a> {
    Live(&'a Environment, &'a Workspace),
    Cached(&'a Group, &'a Summary, Option<Access>),
}

impl TabRow<'_> {
    fn key(&self) -> TabKey {
        match self {
            Self::Live(env, w) => TabKey {
                env: env.id,
                id: w.id.clone(),
            },
            Self::Cached(group, w, _) => TabKey {
                env: group.id,
                id: w.id.clone(),
            },
        }
    }
}

struct Rename {
    key: TabKey,
    field: Field,
}

#[derive(Default)]
pub struct TabUi {
    pub pinned: bool,
    keys: Vec<TabKey>,
    active: Option<TabKey>,
    active_index: usize,
    hover: Option<TabKey>,
    drag: Option<deck::Drag>,
    reveal_hover: bool,
    rename: Option<Rename>,
    offset: f32,
    extent: f32,
    layout: WorkspaceTabLayout,
    sidebar: sidebar::Sidebar,
    motion: deck::Motion,
}

impl WorkspaceTabLayout {
    fn coordinate(self, position: Point<Pixels>) -> f32 {
        match self {
            Self::Top => position.x.into(),
            Self::Sidebar => position.y.into(),
        }
    }
}

impl TabUi {
    fn deck(&self, active: usize, preview: Option<usize>) -> deck::Deck {
        match self.layout {
            WorkspaceTabLayout::Top => {
                deck::Deck::new(self.extent, self.keys.len(), active, preview)
            }
            WorkspaceTabLayout::Sidebar => deck::Deck::sidebar(self.extent, &self.keys),
        }
    }

    pub fn pressed(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take()
            && drag.position.is_some()
        {
            let deck = self.deck(drag.from, None);
            self.offset = deck.reveal(drag.from, self.offset);
        }
    }

    fn press(&mut self, key: &TabKey, pointer: Point<Pixels>, start: f32) {
        let Some(from) = self.keys.iter().position(|k| k == key) else {
            return;
        };
        let mut group = self
            .keys
            .iter()
            .enumerate()
            .filter(|(_, k)| k.env == key.env);
        let first = group.next().unwrap().0;
        let last = group.next_back().map_or(first, |(i, _)| i);
        if first != last || self.sidebar.drawer {
            self.drag = Some(deck::Drag::new(
                from,
                first..=last,
                self.layout.coordinate(pointer),
                start,
            ));
        }
    }

    pub fn editing(&self) -> bool {
        self.rename.is_some()
    }
    pub fn cancel_edit(&mut self) {
        self.rename = None;
    }
    pub fn caret(&self) -> Option<Bounds<Pixels>> {
        self.rename.as_ref()?.field.layout.caret()
    }
    pub fn active_index(&self) -> usize {
        self.active_index
    }
}

fn origin_status(access: Option<Access>, locked: bool) -> (&'static str, &'static str) {
    match (access, locked) {
        (None, false) => ("workspace", "当前设备"),
        (None, true) | (Some(Access::Locked), _) => ("lock", "已锁定"),
        (Some(Access::Ready), false) => ("server", "已连接"),
        (Some(Access::Ready | Access::Checking), _) => ("server", "正在加载"),
        (Some(Access::Offline), _) => ("server", "重连中"),
        (Some(Access::Replaced), _) => ("lock", "已被接管"),
        (Some(Access::Occupied), _) => ("lock", "等待接管"),
        _ => ("lock", "需要登录"),
    }
}

fn clean_name(draft: &str) -> String {
    draft.trim().chars().take(80).collect()
}

impl Workbench {
    pub(crate) fn track_tab(
        &mut self,
        position: Point<Pixels>,
        release: bool,
        cx: &mut Context<Self>,
    ) {
        let ui = &mut self.tab_ui;
        let Some(drag) = ui.drag.as_mut() else { return };
        drag.track(ui.layout.coordinate(position));
        if drag.position.is_none() {
            if release {
                ui.cancel_drag();
                self.defer_drawer_dismiss(cx);
            }
            return;
        }
        ui.reveal_hover = false;
        cx.notify();
        if !release {
            return;
        }
        let drag = ui.drag.take().unwrap();
        let from = drag.from;
        let mut deck = ui.deck(from, None);
        let to = deck.preview(&drag, ui.motion.scroll_offset().clamp(0., deck.max_offset));
        ui.offset = ui.deck(to, None).reveal(to, ui.offset);
        let source = &ui.keys[from];
        if from == to
            || self.env.locked
            || !self.dialogs.is_empty()
            || self.popover.is_some()
            || self.env.id != source.env
            || self.env.doc.active_workspace_id != source.id
            || self.tab_ui.keys != self.tab_keys()
        {
            return;
        }
        let ui = &mut self.tab_ui;
        let action = Action::Reorder(ui.keys[from].id.clone(), ui.keys[to].id.clone());
        let key = ui.keys.remove(from);
        ui.keys.insert(to, key);
        ui.motion.reorder(from, to);
        self.change(action, cx);
    }

    fn origins(&self) -> Vec<&Environment> {
        let mut envs: Vec<_> = std::iter::once(&self.env).chain(&self.parked).collect();
        envs.sort_by_key(|e| {
            (
                e.remote.is_some(),
                self.remote_tabs
                    .groups
                    .iter()
                    .position(|group| group.id == e.id)
                    .unwrap_or(usize::MAX),
            )
        });
        envs
    }

    // Use one order for both layouts and keyboard navigation. Switching swaps
    // the foreground and parked environments, never the device's group order.
    fn tab_rows(&self) -> Vec<TabRow<'_>> {
        let mut rows = Vec::new();
        let mut envs = std::iter::once(&self.env)
            .chain(&self.parked)
            .collect::<Vec<_>>();
        if let Some(i) = envs.iter().position(|e| e.remote.is_none()) {
            let local = envs.swap_remove(i);
            rows.extend(local.doc.workspaces.iter().map(|w| TabRow::Live(local, w)));
        }
        for group in &self.remote_tabs.groups {
            let env = envs
                .iter()
                .position(|e| e.id == group.id)
                .map(|i| envs.swap_remove(i));
            // Keep the cached rows through login, lock and the first bootstrap.
            if let Some(e) = env.filter(|e| e.queue.is_some() || group.workspaces.is_empty()) {
                rows.extend(e.doc.workspaces.iter().map(|w| TabRow::Live(e, w)));
            } else {
                let access = env.and_then(|e| e.remote.as_ref()).map(|r| r.access);
                rows.extend(
                    group
                        .workspaces
                        .iter()
                        .map(|w| TabRow::Cached(group, w, access)),
                );
            }
        }
        for e in envs {
            rows.extend(e.doc.workspaces.iter().map(|w| TabRow::Live(e, w)));
        }
        rows
    }

    fn tab_keys(&self) -> Vec<TabKey> {
        self.tab_rows().iter().map(TabRow::key).collect()
    }

    fn pending_tab(&self) -> Option<&Summary> {
        let remote = self.env.remote.as_ref()?;
        if self.env.queue.is_some() {
            return None;
        }
        let group = self
            .remote_tabs
            .groups
            .iter()
            .find(|g| g.id == self.env.id)?;
        group
            .workspaces
            .iter()
            .find(|w| remote.requested_workspace.as_ref() == Some(&w.id))
            .or_else(|| group.workspaces.first())
    }

    fn current_tab_index(&self, keys: &[TabKey]) -> Option<usize> {
        let id = self
            .pending_tab()
            .map_or(&self.env.doc.active_workspace_id, |w| &w.id);
        keys.iter()
            .position(|k| k.env == self.env.id && k.id == *id)
    }

    fn activate_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.dialogs.is_empty() || self.popover.is_some() {
            return;
        }
        let cached = self
            .remote_tabs
            .groups
            .iter()
            .find(|g| g.id == key.env && g.workspaces.iter().any(|w| w.id == key.id));
        if let Some(group) = cached
            && !std::iter::once(&self.env)
                .chain(&self.parked)
                .any(|e| e.id == key.env)
        {
            self.connect_server_workspace(group.origin.clone(), Some(key.id.clone()), cx);
            self.tab_ui.dismiss_drawer();
            cx.notify();
            return;
        }
        let cached = cached.is_some();
        let Some(env) = self.environment(key.env) else {
            return;
        };
        if env.queue.is_none()
            && cached
            && let Some(remote) = &mut env.remote
        {
            remote.requested_workspace = Some(key.id.clone());
            self.switch(key.env, cx);
            cx.notify();
            return;
        }
        if !env.doc.workspaces.iter().any(|w| w.id == key.id) {
            return;
        }
        self.server_login_seq = self.server_login_seq.wrapping_add(1);
        self.switch(key.env, cx);
        if self.env.id == key.env && self.env.doc.active_workspace_id != key.id {
            self.change(Action::Switch(key.id.clone()), cx);
        }
    }

    pub fn cycle_workspace(&mut self, reverse: bool, cx: &mut Context<Self>) {
        let keys = self.tab_keys();
        if let Some(i) = self.current_tab_index(&keys) {
            let step = if reverse { keys.len() - 1 } else { 1 };
            self.activate_tab(&keys[(i + step) % keys.len()], cx);
        }
    }

    pub fn select_workspace_number(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(key) = self.tab_keys().get(index) {
            self.activate_tab(key, cx);
        }
    }

    pub fn new_workspace(&mut self, cx: &mut Context<Self>) {
        if self.tab_ui.editing() || !self.dialogs.is_empty() || self.popover.is_some() {
            return;
        }
        if self.parked.is_empty() {
            if !self.env.locked {
                self.change(Action::Add, cx);
            }
            return;
        }
        let mut options = Vec::new();
        let mut selected = 0;
        for env in self.origins() {
            let env_id = env.id;
            let count = env.doc.workspaces.len();
            let is_remote = env.remote.is_some();
            let (_, status) = origin_status(env.remote.as_ref().map(|r| r.access), env.locked);
            let available = !env.locked && count < model::MAX_WORKSPACES;
            let reason = if env.locked {
                Some(status)
            } else if count >= model::MAX_WORKSPACES {
                Some("已达上限")
            } else {
                None
            };
            let (title, subtitle, icon_color) = if let Some(remote) = &env.remote {
                let origin = remote.client.origin();
                let color = self.server_icon_color(&origin);
                let title = self.server_names.get(&origin).cloned().unwrap_or_else(|| {
                    let host = origin
                        .strip_prefix("https://")
                        .or_else(|| origin.strip_prefix("http://"))
                        .unwrap_or(&origin)
                        .trim_end_matches('/')
                        .to_owned();
                    if host.is_empty() {
                        origin.clone()
                    } else {
                        host
                    }
                });
                (title, origin, color)
            } else {
                (
                    "本机工作台".to_owned(),
                    "当前设备 · 本地终端与文件".to_owned(),
                    None,
                )
            };
            if env_id == self.env.id && available {
                selected = options.len();
            }
            options.push(OriginOption {
                env_id,
                icon_color,
                title,
                subtitle,
                status,
                is_remote,
                count,
                available,
                reason,
            });
        }
        if !options.get(selected).is_some_and(|o| o.available)
            && let Some(first_avail) = options.iter().position(|o| o.available)
        {
            selected = first_avail;
        }
        self.show(
            Dialog::new("选择工作区来源")
                .workspace_origin_dialog(OriginPicker { options, selected }),
            cx,
        );
    }

    pub(crate) fn confirm_workspace_origin(
        &mut self,
        explicit: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self
            .dialogs
            .last()
            .and_then(|d| d.workspace_origin_dialog.as_ref())
            .and_then(|p| {
                let idx = explicit.unwrap_or(p.selected);
                p.options.get(idx).filter(|o| o.available).map(|o| o.env_id)
            });
        self.dismiss(window, cx);
        if let Some(id) = target {
            self.switch(id, cx);
            if self.env.id == id && !self.env.locked {
                self.change(Action::Add, cx);
            }
        }
    }

    pub(crate) fn workspace_origin_dialog_view(
        &self,
        d: &Dialog,
        picker: &OriginPicker,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let has_available = picker.options.iter().any(|o| o.available);

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_start()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XXL))
            .pt(px(space::XL))
            .pb(px(space::LG))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::XXS))
                    .min_w_0()
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .text_color(rgb(t.text_strong))
                            .child("选择工作区来源"),
                    )
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.muted))
                            .truncate()
                            .child("选择要在哪台设备或远程服务器上新建工作区"),
                    ),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let mut list = div()
            .flex()
            .flex_col()
            .px(px(14.))
            .pb(px(14.))
            .gap(px(space::SM));

        for (i, opt) in picker.options.iter().enumerate() {
            let selected = opt.available && picker.selected == i;
            let glyph = if !opt.available {
                "lock"
            } else if opt.is_remote {
                "server"
            } else {
                "computer"
            };
            let icon_fg = if !opt.available {
                t.warning
            } else if let Some(ink) = opt.icon_color {
                ink
            } else if opt.is_remote {
                t.signature
            } else {
                t.accent
            };
            let badge_label = opt.reason.unwrap_or(opt.status);
            let dot_color = if !opt.available { t.warning } else { icon_fg };
            let full = opt.count >= model::MAX_WORKSPACES;
            let ratio = (opt.count as f32 / model::MAX_WORKSPACES as f32).clamp(0., 1.);
            let bar_w = 36.;

            list = list.child(
                div()
                    .id(("ws-origin", i))
                    .role(Role::Button)
                    .aria_label(format!("{} · {}", opt.title, badge_label))
                    .relative()
                    .overflow_hidden()
                    .h(px(54.))
                    .px(px(14.))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(if selected {
                        t.sidebar_active_pill_border().into()
                    } else {
                        gpui::transparent_black()
                    })
                    .when(selected, |row| {
                        row.bg(t.sidebar_active_pill_bg())
                            .shadow(t.sidebar_active_row_shadow())
                            .child(
                                div()
                                    .absolute()
                                    .left(px(space::SM))
                                    .top(px(10.))
                                    .bottom(px(10.))
                                    .w(px(2.5))
                                    .rounded_full()
                                    .bg(rgb(t.selection_marker))
                                    .shadow(t.sidebar_active_rail_shadow()),
                            )
                    })
                    .when(!opt.available, |row| row.opacity(opacity::DISABLED))
                    .when(opt.available, |row| {
                        row.cursor_pointer()
                            .hover(move |s| {
                                if selected {
                                    s
                                } else {
                                    s.bg(t.sidebar_hover_pill_bg())
                                        .border_color(t.sidebar_hover_pill_border())
                                }
                            })
                            .on_mouse_move(cx.listener(move |v, _, _, cx| {
                                if let Some(p) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.workspace_origin_dialog.as_mut())
                                    && p.selected != i
                                {
                                    p.selected = i;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.confirm_workspace_origin(Some(i), w, cx);
                            }))
                    })
                    .flex()
                    .items_center()
                    .gap(px(space::LG))
                    .child(
                        div()
                            .ml(px(space::XS))
                            .size(px(size::CONTROL_LG))
                            .rounded(px(radius::LG))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(glyph, size::ICON_SM, icon_fg)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::XXS))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(space::MD))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .typo(Type::BODY_STRONG)
                                            .text_color(rgb(if selected {
                                                t.text_strong
                                            } else {
                                                t.text
                                            }))
                                            .truncate()
                                            .child(opt.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(space::XS))
                                            .child(
                                                div()
                                                    .size(px(5.))
                                                    .rounded_full()
                                                    .bg(rgb(dot_color)),
                                            )
                                            .child(
                                                div()
                                                    .typo(Type::CAPTION)
                                                    .text_color(rgb(if !opt.available {
                                                        t.warning
                                                    } else {
                                                        t.muted
                                                    }))
                                                    .child(badge_label),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(mono())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(opt.subtitle.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(space::XS))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::CAPTION)
                                    .child(
                                        div()
                                            .text_color(rgb(if full {
                                                t.warning
                                            } else if selected {
                                                t.text
                                            } else {
                                                t.dim
                                            }))
                                            .child(opt.count.to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(t.dim))
                                            .child(format!("/{}", model::MAX_WORKSPACES)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(bar_w))
                                    .h(px(3.))
                                    .rounded_full()
                                    .bg(rgb(t.subtle))
                                    .overflow_hidden()
                                    .child(div().h_full().w(px(bar_w * ratio)).rounded_full().bg(
                                        rgb(if full {
                                            t.warning
                                        } else if selected {
                                            t.selection_marker
                                        } else {
                                            t.muted
                                        }),
                                    )),
                            ),
                    ),
            );
        }

        let keycap = |label: &'static str| {
            div()
                .h(px(18.))
                .min_w(px(18.))
                .px(px(5.))
                .rounded(px(radius::SM))
                .bg(rgb(t.raised))
                .border_1()
                .border_color(rgb(t.subtle))
                .flex()
                .items_center()
                .justify_center()
                .font_family(mono())
                .typo(Type::MICRO)
                .text_color(rgb(t.muted))
                .child(label)
        };

        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XXL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child(keycap("↑↓"))
                    .child("选择")
                    .child(keycap("↵"))
                    .child("确认"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        action_button(
                            "ws-origin-cancel",
                            "",
                            "取消",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
                    )
                    .when(has_available, |bar| {
                        bar.child(
                            action_button(
                                "ws-origin-confirm",
                                "plus",
                                "新建工作区",
                                ButtonTone::Primary,
                                t,
                                true,
                            )
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.confirm_workspace_origin(None, w, cx);
                            })),
                        )
                    }),
            );

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(436.))
            .max_w(relative(0.92))
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(list)
            .child(footer);

        let closing = d.closing;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(!closing, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
                )
            })
            .child(panel)
            .into_any_element()
    }

    pub fn rename_tab(&mut self, id: String, select_all: bool, cx: &mut Context<Self>) {
        if self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let Some(w) = self.env.doc.workspaces.iter().find(|w| w.id == id) else {
            return;
        };
        let mut field = Field::new("工作区名称", w.name.clone(), false);
        if select_all {
            field.anchor = 0;
        }
        self.last_input = Instant::now();
        self.marked.abandon();
        self.cancel_pointer();
        self.report_focus(false);
        self.tab_ui.rename = Some(Rename {
            key: TabKey {
                env: self.env.id,
                id,
            },
            field,
        });
        cx.notify();
    }

    pub(crate) fn blur_tab_rename(&mut self, cx: &mut Context<Self>) {
        self.finish_rename(true, cx);
    }

    fn finish_rename(&mut self, commit: bool, cx: &mut Context<Self>) {
        let Some(edit) = self.tab_ui.rename.take() else {
            return;
        };
        self.marked.abandon();
        self.report_focus(self.active);
        let name = clean_name(edit.field.value());
        if commit && !name.is_empty() && !self.env.locked && self.env.id == edit.key.env {
            self.change(Action::Rename(edit.key.id, name), cx);
        }
        cx.notify();
    }

    pub fn tab_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.tab_ui.rename else {
            return false;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.finish_rename(false, cx),
            "enter" | "return" | "tab" => self.finish_rename(true, cx),
            key if !event.prefer_character_input
                && edit.field.key(key, event.keystroke.modifiers, cx) =>
            {
                cx.notify()
            }
            _ => return false,
        }
        true
    }

    pub fn tab_rename_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &mut self.tab_ui.rename else {
            return false;
        };
        if !self.env.locked && self.env.id == edit.key.env {
            edit.field.insert(text);
            cx.notify();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, TabKey, Uuid, clean_name, origin_status};

    #[test]
    fn tab_keys_do_not_alias_equal_ids() {
        let [a, b] = [Uuid::new_v4(), Uuid::new_v4()];
        assert_ne!(
            TabKey {
                env: a,
                id: "1".into()
            },
            TabKey {
                env: b,
                id: "1".into()
            }
        );
    }

    #[test]
    fn disconnected_tabs_show_the_correct_recovery_state() {
        assert_eq!(origin_status(None, false), ("workspace", "当前设备"));
        assert_eq!(
            origin_status(Some(Access::Ready), false),
            ("server", "已连接")
        );
        assert_eq!(
            origin_status(Some(Access::Offline), true),
            ("server", "重连中")
        );
        assert_eq!(
            origin_status(Some(Access::Replaced), true),
            ("lock", "已被接管")
        );
        assert_eq!(
            origin_status(Some(Access::Locked), true),
            ("lock", "已锁定")
        );
    }

    #[test]
    fn inline_rename_limits_characters_without_splitting_unicode() {
        assert_eq!(clean_name("  中文  "), "中文");
        assert!(clean_name("   ").is_empty());
        assert_eq!(clean_name(&"🚀".repeat(90)), "🚀".repeat(80));
    }
}
