mod deck;
mod view;

use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    dialogs::{Dialog, Field},
    theme::{mono, tabular_figures},
    ui::{ButtonTone, action_button, icon, status_badge, tool},
    workbench::{Environment, Workbench},
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_client::Access;
use std::time::Instant;
use uuid::Uuid;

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

struct Rename {
    key: TabKey,
    field: Field,
}

#[derive(Default)]
pub struct TabUi {
    pub pinned: bool,
    order: Vec<Uuid>,
    keys: Vec<TabKey>,
    active: Option<TabKey>,
    active_index: usize,
    hover: Option<TabKey>,
    drag: Option<deck::Drag>,
    reveal_hover: bool,
    rename: Option<Rename>,
    offset: f32,
    width: f32,
    motion: deck::Motion,
}

impl TabUi {
    pub fn pressed(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take()
            && drag.x.is_some()
        {
            let deck = deck::Deck::new(self.width, self.keys.len(), drag.from, None);
            self.offset = deck.reveal(drag.from, self.offset);
        }
    }

    fn press(&mut self, key: &TabKey, pointer: f32, left: f32) {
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
        if first != last {
            self.drag = Some(deck::Drag::new(from, first..=last, pointer, left));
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

    // Switching swaps env with a parked environment; never use that physical
    // order as the visual order or as the keyboard navigation order.
    fn sync_order(&mut self, ids: &[Uuid]) {
        self.order.retain(|id| ids.contains(id));
        for id in ids {
            if !self.order.contains(id) {
                self.order.push(*id);
            }
        }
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
    pub(crate) fn track_tab(&mut self, x: Pixels, release: bool, cx: &mut Context<Self>) {
        let ui = &mut self.tab_ui;
        let Some(drag) = ui.drag.as_mut() else { return };
        drag.track(x.into());
        if drag.x.is_none() {
            if release {
                ui.cancel_drag();
            }
            return;
        }
        ui.hover = None;
        ui.reveal_hover = false;
        cx.notify();
        if !release {
            return;
        }
        let from = drag.from;
        let mut deck = deck::Deck::new(ui.width, ui.keys.len(), from, None);
        let to = deck.preview(drag, ui.motion.scroll_offset().clamp(0., deck.max_offset));
        ui.drag = None;
        ui.offset = deck::Deck::new(ui.width, ui.keys.len(), to, None).reveal(to, ui.offset);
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
                self.tab_ui
                    .order
                    .iter()
                    .position(|id| *id == e.id)
                    .unwrap_or(usize::MAX),
            )
        });
        envs
    }

    fn tab_keys(&self) -> Vec<TabKey> {
        self.origins()
            .into_iter()
            .flat_map(|e| {
                e.doc.workspaces.iter().map(move |w| TabKey {
                    env: e.id,
                    id: w.id.clone(),
                })
            })
            .collect()
    }

    fn activate_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.dialogs.is_empty() || self.popover.is_some() {
            return;
        }
        if !self
            .environment(key.env)
            .is_some_and(|env| env.doc.workspaces.iter().any(|w| w.id == key.id))
        {
            return;
        }
        self.switch(key.env, cx);
        if self.env.id == key.env && self.env.doc.active_workspace_id != key.id {
            self.change(Action::Switch(key.id.clone()), cx);
        }
    }

    pub fn cycle_workspace(&mut self, reverse: bool, cx: &mut Context<Self>) {
        let keys = self.tab_keys();
        if let Some(i) = keys
            .iter()
            .position(|k| k.env == self.env.id && k.id == self.env.doc.active_workspace_id)
        {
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
            let available = !env.locked && count < 10;
            let reason = if env.locked {
                Some(status)
            } else if count >= 10 {
                Some("已达上限")
            } else {
                None
            };
            let (title, subtitle, icon_color) = if let Some(remote) = &env.remote {
                let origin = remote.client.origin();
                let color = self.server_icon_color(&origin);
                (origin.clone(), origin, color)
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
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .px(px(space::XL))
            .py(px(space::LG))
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
                            .size(px(30.))
                            .rounded(px(radius::MD))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("workspace", size::ICON_MD, t.accent)),
                    )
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
                    ),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let mut list = div()
            .flex()
            .flex_col()
            .px(px(space::XL))
            .py(px(space::LG))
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
            let badge_label = opt.reason.unwrap_or(opt.status);
            let badge_dot = if !opt.available {
                Some(t.warning)
            } else if opt.is_remote {
                Some(t.accent)
            } else {
                Some(t.signature)
            };

            list = list.child(
                div()
                    .id(("ws-origin", i))
                    .role(Role::Button)
                    .aria_label(format!("{} · {}", opt.title, badge_label))
                    .relative()
                    .overflow_hidden()
                    .h(px(48.))
                    .px(px(space::LG))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(rgb(if selected {
                        t.selection_border()
                    } else {
                        t.subtle
                    }))
                    .when(selected, |row| row.bg(t.active_row_bg()))
                    .when(!selected, |row| row.bg(rgb(t.panel_bg())))
                    .when(!opt.available, |row| row.opacity(opacity::DISABLED))
                    .when(opt.available, |row| {
                        row.cursor_pointer()
                            .hover(move |s| {
                                if selected {
                                    s
                                } else {
                                    s.bg(rgb(t.hover)).border_color(rgb(t.border))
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
                    .gap(px(space::MD))
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(radius::MD))
                            .bg(rgb(if selected { t.accent_bg } else { t.raised }))
                            .border_1()
                            .border_color(rgb(if selected {
                                t.group_heading_border()
                            } else {
                                t.border
                            }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(
                                glyph,
                                size::ICON_SM,
                                if opt.available
                                    && let Some(color) = opt.icon_color
                                {
                                    color
                                } else if selected {
                                    t.selection_marker
                                } else {
                                    t.icon
                                },
                            )),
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
                                    .gap(px(space::SM))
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
                                    .child(status_badge(
                                        badge_label,
                                        badge_dot,
                                        if !opt.available {
                                            t.warning
                                        } else if selected {
                                            t.accent
                                        } else {
                                            t.muted
                                        },
                                        if !opt.available {
                                            t.warning_bg
                                        } else if selected {
                                            t.accent_bg
                                        } else {
                                            t.raised
                                        },
                                        if !opt.available {
                                            t.warning
                                        } else if selected {
                                            t.group_heading_border()
                                        } else {
                                            t.border
                                        },
                                    )),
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
                            .items_center()
                            .gap(px(space::SM))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .h(px(20.))
                                    .px(px(space::SM))
                                    .rounded(px(radius::SM))
                                    .bg(rgb(t.raised))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .font_family(mono())
                                    .font_features(tabular_figures())
                                    .typo(Type::MICRO)
                                    .text_color(rgb(if opt.count >= 10 {
                                        t.warning
                                    } else {
                                        t.muted
                                    }))
                                    .child(format!("{} / 10", opt.count)),
                            )
                            .when(opt.available, |r| {
                                r.child(icon(
                                    "forward",
                                    size::ICON_XS,
                                    if selected { t.selection_marker } else { t.dim },
                                ))
                            }),
                    ),
            );
        }

        let footer = div()
            .h(px(size::DIALOG_FOOTER))
            .px(px(space::XL))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .child(
                div()
                    .typo(Type::CAPTION)
                    .text_color(rgb(t.dim))
                    .child("↑↓ 选择 · Enter 新建"),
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

    pub fn workspace_picker(&mut self, cx: &mut Context<Self>) {
        let mut dialog = Dialog::new("切换工作区");
        for env in self.origins() {
            for w in &env.doc.workspaces {
                let key = TabKey {
                    env: env.id,
                    id: w.id.clone(),
                };
                let icon = if env.id == self.env.id && w.id == env.doc.active_workspace_id {
                    "check"
                } else if env.locked {
                    "lock"
                } else if env.remote.is_some() {
                    "server"
                } else {
                    "workspace"
                };
                let label = if self.parked.is_empty() {
                    w.name.clone()
                } else {
                    format!("{} · {}", w.name, env.title())
                };
                dialog = dialog.action(icon, label, move |v, _, _, cx| v.activate_tab(&key, cx));
            }
        }
        self.show(dialog, cx)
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
    use super::{Access, TabKey, TabUi, Uuid, clean_name, origin_status};

    #[test]
    fn environment_switch_does_not_renumber_tabs_or_alias_equal_ids() {
        let [a, b, c] = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        let mut ui = TabUi::default();
        ui.sync_order(&[a, b, c]);
        ui.sync_order(&[c, b, a]);
        assert_eq!(ui.order, [a, b, c]);
        ui.sync_order(&[c, a]);
        assert_eq!(ui.order, [a, c]);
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
