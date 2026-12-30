//! The workspace always owns the session and layout leaf. A detached window
//! hosts only its interactive surface, with its own focus, IME and overlays.
mod connection;
mod placeholder;

use super::Pane;
use crate::{
    design::{size as geometry, space},
    platform::window::{needs_floating_close_button, titlebar_drag_region},
    ui::tool_with_hint,
    workbench::{Environment, WindowSetup, Workbench},
    workspace::model::{self, Action},
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::LayoutNode;
use std::time::Instant;
use uuid::Uuid;

type Handle = WindowHandle<Workbench>;

fn placement(area: Bounds<Pixels>, count: usize) -> Bounds<Pixels> {
    // Preserve the visible size and cascade position, including the first
    // window's distance from the work area edges.
    let shadow = geometry::FLOAT_SHADOW_INSET;
    let width = px(geometry::FLOAT_WIDTH + 2. * shadow).min(area.size.width);
    let height = px(geometry::FLOAT_HEIGHT + 2. * shadow).min(area.size.height);
    let inset = px(space::XL - shadow + (count % 8) as f32 * geometry::TITLEBAR);
    Bounds::new(
        point(
            (area.right() - width - inset).max(area.left()),
            (area.bottom() - height - inset).max(area.top()),
        ),
        size(width, height),
    )
}

impl Pane {
    // Invalidate even a Windows resize already waiting on the debounce timer.
    fn reset_grid(&mut self) {
        self.debounce = None;
        self.resize_token = self.resize_token.wrapping_add(1);
        self.grid = None;
        self.damaged = true;
    }

    fn detach(&mut self, handle: Handle, generation: Uuid) -> Option<Pane> {
        if self.floating.is_some() || self.generation() != Some(generation) {
            return None;
        }
        let borrowed = self.session.as_deref()?.clone();
        self.focus(false);
        self.reset_grid();
        self.floating = Some(handle);
        Some(Pane {
            borrowed: Some(borrowed),
            local: self.local,
            frame: self.frame.take(),
            search: self.search.take(),
            damaged: true,
            ..Default::default()
        })
    }

    fn restore(&mut self, handle: Handle, detached: &mut Pane) -> bool {
        if self.floating != Some(handle) {
            return false;
        }
        self.floating = None;
        self.reset_grid();
        // A native close may race a target change. Retire the handle even
        // then, without importing another session's frame or query.
        if self.generation() == detached.generation() {
            self.frame = detached.frame.take();
            self.search = detached.search.take();
        }
        true
    }
}

impl Workbench {
    pub(crate) fn float_terminal(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.owner.is_some() || self.env.locked || !self.dialogs.is_empty() {
            return;
        }
        let node = model::block(&self.env.doc);
        let LayoutNode::Terminal {
            block_id,
            profile_id,
            ..
        } = node
        else {
            return;
        };
        let Some(pane) = self.env.pane() else { return };
        if let Some(handle) = pane.floating {
            let _ = handle.update(cx, |_, w, _| w.activate_window());
            return;
        }
        let Some(generation) = pane.generation() else {
            self.message("终端尚未连接", cx);
            return;
        };
        let id = block_id.clone();
        let env_id = self.env.id;
        let owner = window.window_handle().downcast::<Self>().unwrap();
        let parent = cx.weak_entity();
        let count = std::iter::once(&self.env)
            .chain(&self.parked)
            .flat_map(|e| e.panes.values())
            .filter(|p| p.floating.is_some())
            .count();
        let display = window.display(cx);
        let area = display
            .as_ref()
            .map_or_else(|| window.bounds(), |d| d.visible_bounds());
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(placement(area, count))),
            display_id: display.map(|d| d.id()),
            window_min_size: Some(size(
                px(geometry::FLOAT_MIN_WIDTH + 2. * geometry::FLOAT_SHADOW_INSET),
                px(geometry::FLOAT_MIN_HEIGHT + 2. * geometry::FLOAT_SHADOW_INSET),
            )),
            titlebar: Some(TitlebarOptions {
                title: Some(
                    format!("{} · {}", self.env.label(profile_id), crate::APP_TITLE).into(),
                ),
                appears_transparent: true,
                traffic_light_position: Some(point(
                    px(geometry::MAC_TRAFFIC_LIGHT_LEFT),
                    px(geometry::MAC_TRAFFIC_LIGHT_TOP),
                )),
            }),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            app_id: Some(crate::APP_ID.into()),
            is_movable: true,
            is_resizable: true,
            ..Default::default()
        };

        // A one-leaf document reuses terminal rendering and input routing.
        // It has no persistence queue, profile loader or session launcher.
        let mut doc = model::initial();
        doc.recent_profile_ids = self.env.doc.recent_profile_ids.clone();
        let workspace = model::current_mut(&mut doc);
        workspace.active_block_id = id.clone();
        workspace.layout = node.clone();
        let mut notifications = super::attention::Notifications::default();
        notifications.preferences = self.notifications.preferences;
        let mut setup = WindowSetup {
            owner: Some(owner),
            host: self.host.clone(),
            smoke: self.smoke,
            notice: None,
            notifications,
            display: self.display,
            app_settings: self.app_settings,
            env: Environment {
                id: env_id,
                settings: self.env.settings,
                doc,
                panes: Default::default(),
                tools: Default::default(),
                queue: None,
                profiles: self.env.profiles.clone(),
                locked: false,
                remote: self.env.remote.as_ref().map(|r| crate::servers::Remote {
                    client: r.client.clone(),
                    access: r.access,
                    inventory: Default::default(),
                    revision: 0,
                    loading: false,
                    error: None,
                }),
                last_input: Instant::now(),
            },
        };
        let opening = cx.open_window(options, move |window, cx| {
            let handle = window.window_handle().downcast::<Self>().unwrap();
            // open_window is asynchronous. Claim the grid only after a native
            // window exists, and only if the same session is still available.
            let pane = parent
                .update(cx, |main, cx| {
                    let current = main.env.id == env_id;
                    let env = main.environment(env_id).filter(|e| !e.locked)?;
                    let pane = env.panes.get_mut(&id)?.detach(handle, generation)?;
                    env.sync_visible_blocks(current);
                    if main.env.id == env_id && main.env.active() == id {
                        main.marked.abandon();
                        main.cancel_pointer();
                        main.pasting = None;
                        main.caret = None;
                    }
                    cx.notify();
                    Some(pane)
                })
                .ok()
                .flatten();
            let Some(pane) = pane else {
                setup.env.locked = true;
                window.defer(cx, |w, _| w.remove_window());
                return cx.new(|cx| Self::for_window(setup, window, cx));
            };
            setup.env.panes.insert(id.clone(), pane);
            let root = cx.new(|cx| {
                #[cfg(windows)]
                crate::platform::window::floating_frame::install(window, cx);
                let mut view = Self::for_window(setup, window, cx);
                view.toggle_pin(window, cx);
                if let Some(main) = parent.upgrade() {
                    cx.observe_in(&main, window, move |view, main, w, cx| {
                        view.sync_owner(main, handle, w, cx);
                    })
                    .detach();
                }
                view.report_focus(view.active);
                view
            });
            // Native close, shortcut and either restore button converge here.
            // Never close or restart the session when the surface goes away.
            let _ = parent.update(cx, |_, cx| {
                cx.observe_release(&root, move |main, view, cx| {
                    let current = main.env.id == env_id;
                    let Some(env) = main.environment(env_id) else {
                        return;
                    };
                    if let Some(pane) = env.panes.get_mut(&id)
                        && let Some(surface) = view.env.panes.get_mut(&id)
                        && pane.restore(handle, surface)
                    {
                        env.sync_visible_blocks(current);
                        if current && main.env.active() == id {
                            main.report_focus(main.active);
                        }
                        cx.notify();
                    }
                })
                .detach();
            });
            root
        });
        cx.spawn(async move |this, cx| {
            if let Err(err) = opening.await {
                let _ = this.update(cx, |main, cx| {
                    main.message(format!("无法打开悬浮终端 · {err}"), cx)
                });
            }
        })
        .detach();
    }

    // Called even when the main window is minimized. Lock or access loss
    // retires the entire surface, including its cached frame and pending paste.
    fn sync_owner(
        &mut self,
        main: Entity<Self>,
        handle: Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let main = main.read(cx);
        let source = std::iter::once(&main.env)
            .chain(&main.parked)
            .find(|env| env.id == self.env.id && !env.locked);
        let Some(env) = source.filter(|e| {
            e.panes
                .get(self.env.active())
                .is_some_and(|p| p.floating == Some(handle))
        }) else {
            self.env.locked = true;
            self.pasting = None;
            self.marked.abandon();
            self.clear_overlays(cx);
            window.remove_window();
            return;
        };
        let settings_changed = self.app_settings != main.app_settings
            || self.env.settings != env.settings
            || self.display.manual != main.display.manual
            || self.notifications.preferences != main.notifications.preferences;
        if settings_changed {
            self.app_settings = main.app_settings;
            self.env.settings = env.settings;
            self.display = main.display;
            self.notifications.preferences = main.notifications.preferences;
        }
        let id = self.env.active();
        let Some(node @ LayoutNode::Terminal { profile_id, .. }) = model::lookup(&env.doc, id)
        else {
            window.remove_window();
            return;
        };
        let pane = &env.panes[id];
        let surface = self.env.pane().unwrap();
        let replaced = pane.generation() != surface.generation()
            || pane.stopping != surface.stopping
            || pane.error != surface.error;
        if replaced {
            let grid = surface.grid;
            self.env.panes.insert(
                id.to_owned(),
                Pane {
                    local: pane.local,
                    borrowed: pane.session.as_deref().cloned(),
                    grid,
                    stopping: pane.stopping,
                    error: pane.error.clone(),
                    damaged: true,
                    ..Default::default()
                },
            );
        }
        let profiles_changed = self.env.profiles != env.profiles;
        let binding_changed = model::block(&self.env.doc) != node;
        if profiles_changed {
            self.env.profiles.clone_from(&env.profiles);
        }
        if self.env.doc.recent_profile_ids != env.doc.recent_profile_ids {
            self.env
                .doc
                .recent_profile_ids
                .clone_from(&env.doc.recent_profile_ids);
        }
        if binding_changed || profiles_changed {
            model::current_mut(&mut self.env.doc)
                .layout
                .clone_from(node);
            window.set_window_title(&format!(
                "{} · {}",
                self.env.label(profile_id),
                crate::APP_TITLE
            ));
        }
        if replaced {
            self.pasting = None;
            self.marked.abandon();
            self.cancel_pointer();
            self.caret = None;
            self.clear_overlays(cx);
        } else if profiles_changed && self.popover.as_ref().is_some_and(|p| p.picker.is_some()) {
            // Discard the search index and groups for the previous directory.
            self.close_popover(cx);
        }
        if settings_changed || replaced || profiles_changed || binding_changed {
            cx.notify();
        }
    }

    pub(super) fn refresh_floating(
        &mut self,
        env: Uuid,
        id: &str,
        generation: Uuid,
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self
            .environment(env)
            .filter(|e| !e.locked)
            .and_then(|e| e.panes.get(id))
        else {
            return;
        };
        let Some(window) = pane.floating else { return };
        if pane.generation() != Some(generation) {
            return;
        }
        let warning = pane.session.as_ref().and_then(|s| s.take_warning());
        if let Ok(entity) = window.entity(cx) {
            entity.update(cx, |view, cx| {
                if let Some(pane) = view.env.panes.get_mut(id) {
                    pane.damaged = true;
                }
                if let Some(warning) = warning {
                    view.message(warning, cx);
                }
                cx.notify();
            });
        }
    }

    pub(crate) fn touch_owner(&self, cx: &mut Context<Self>) {
        let Some(owner) = self.owner else { return };
        if let Ok(main) = owner.entity(cx) {
            main.update(cx, |main, cx| {
                let current = main.env.id == self.env.id;
                let Some(env) = main.environment(self.env.id) else {
                    return;
                };
                env.last_input = Instant::now();
                if let Some(pane) = env.panes.get_mut(self.env.active())
                    && pane.unread
                {
                    pane.unread = false;
                    cx.notify();
                }
                if current {
                    main.last_input = Instant::now();
                }
            });
        }
    }

    pub(crate) fn restore_terminal(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner else { return };
        let env = self.env.id;
        let id = self.env.active().to_owned();
        window.remove_window();
        // AppKit queues native close on the foreground executor. Enqueue
        // activation after it so another floating window doesn't take focus.
        cx.spawn(async move |_, cx| {
            let _ = owner.update(cx, |main, w, cx| {
                w.activate_window();
                if !main.dialogs.is_empty() || main.env.locked {
                    return;
                }
                main.switch(env, cx);
                if main.env.id != env || main.env.locked {
                    return;
                }
                if let Some(tab) = main
                    .env
                    .doc
                    .workspaces
                    .iter()
                    .find(|ws| model::all(&ws.layout).iter().any(|n| model::key(n) == id))
                    .map(|ws| ws.id.clone())
                {
                    main.change(Action::Switch(tab), cx);
                    main.change(Action::Focus(id), cx);
                }
            });
        })
        .detach();
    }
}

impl Workbench {
    pub(super) fn floating_header(
        &self,
        bar: Stateful<Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme();
        let pinned = self.tab_ui.pinned;
        // Native dragging must not intercept the picker or SSH details.
        let drag = titlebar_drag_region().flex_1().min_w(px(space::XXL));
        bar.h(px(geometry::FLOAT_HEADER_HEIGHT))
            .pl(px(geometry::FLOAT_HEADER_INSET))
            .child(drag)
            .child(
                tool_with_hint(
                    "float-search",
                    "search",
                    "",
                    t,
                    self.env.pane().is_some_and(|p| p.search.is_some()),
                    "查找终端输出",
                )
                .on_click(cx.listener(|v, _, _, cx| v.toggle_search(cx))),
            )
            .child(
                tool_with_hint(
                    "float-pin",
                    "pin",
                    "",
                    t,
                    pinned,
                    if pinned {
                        "取消置顶"
                    } else {
                        "置顶窗口"
                    },
                )
                .aria_toggled(pinned.into())
                .on_click(cx.listener(|v, _, w, cx| v.toggle_pin(w, cx))),
            )
            .child(
                tool_with_hint(
                    "float-restore",
                    "exitPictureInPicture",
                    "",
                    t,
                    false,
                    "还原到原分屏",
                )
                .on_click(cx.listener(|v, _, w, cx| v.restore_terminal(w, cx))),
            )
            .when(needs_floating_close_button(window), |bar| {
                bar.child(
                    tool_with_hint("float-close", "close", "", t, false, "关闭小窗并还原终端")
                        .on_click(|_, w, _| w.remove_window()),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{geometry, placement, space};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn windows_cascade_within_the_selected_display() {
        let area = Bounds::new(point(px(-1800.), px(30.)), size(px(1800.), px(1100.)));
        let first = placement(area, 0);
        let second = placement(area, 1);
        let panel = first.inset(px(geometry::FLOAT_SHADOW_INSET));
        assert_eq!(
            panel.size,
            size(px(geometry::FLOAT_WIDTH), px(geometry::FLOAT_HEIGHT))
        );
        assert_eq!(area.right() - panel.right(), px(space::XL));
        assert_eq!(area.bottom() - panel.bottom(), px(space::XL));
        assert!(second.left() < first.left() && second.top() < first.top());
        for n in 0..16 {
            let bounds = placement(area, n);
            assert!(bounds.left() >= area.left() && bounds.top() >= area.top());
            assert!(bounds.right() <= area.right() && bounds.bottom() <= area.bottom());
        }
        let small = Bounds::new(point(px(40.), px(30.)), size(px(420.), px(280.)));
        assert_eq!(placement(small, 7), small);
    }
}
