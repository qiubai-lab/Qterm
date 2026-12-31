//! Exercise overlapping transitions without touching a real profile or changing
//! system accessibility preferences.
use super::{AppTheme, Workbench, tui};
use crate::{design::size, dialogs::Dialog, popover::Popover};
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseMoveEvent, PlatformInput, WeakEntity, point, px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

async fn wait(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

/// Exercise the actual appearance picker and two live workspaces on a disposable profile.
pub(super) async fn workspace_switch(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
    sidebar: bool,
) -> Result<()> {
    use crate::workspace::{model::Action, stage::SwitchEffect, tabs::WorkspaceTabLayout};
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, size};
    use qterm_core::domain::workspace::SplitDirection;

    tui::until(view, cx, "workspace switch", |_| true).await?;
    handle.update(cx, |_, w, _| w.resize(size(px(768.), px(564.))))?;
    let (first, scroll) = view
        .update(cx, |v, cx| {
            v.app_settings.appearance.theme = match std::env::var("QTERM_SMOKE_THEME").as_deref() {
                Ok("dark") => AppTheme::Dark,
                Ok("light") => AppTheme::Light,
                _ => AppTheme::Cyberpunk,
            };
            v.settings_at(1, cx);
            let ed = v.dialogs.last()?.settings_editor.as_ref()?;
            Some((
                v.env.doc.active_workspace_id.clone(),
                ed.detail_scroll.clone(),
            ))
        })?
        .context("appearance did not open")?;
    wait(cx, 450).await;
    let bounds = scroll.bounds();
    ensure!(bounds.size.height > px(0.) && scroll.max_offset().y == px(0.));
    let click = |position, cx: &mut AsyncApp| {
        handle.update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    click_count: 1,
                    position,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    click_count: 1,
                    position,
                    ..Default::default()
                }),
                cx,
            );
        })
    };
    let layout = if sidebar {
        click(
            point(
                bounds.left() + bounds.size.width * 0.75,
                bounds.bottom() - px(126.),
            ),
            cx,
        )?;
        wait(cx, 100).await;
        WorkspaceTabLayout::Sidebar
    } else {
        WorkspaceTabLayout::Top
    };
    // The compact effect selection is independent of the layout draft.
    click(
        point(
            bounds.left() + bounds.size.width * 0.75,
            bounds.bottom() - px(24.),
        ),
        cx,
    )?;
    wait(cx, 600).await;
    ensure!(
        view.update(cx, |v, _| {
            v.app_settings.workspace.effect == SwitchEffect::Slide
                && v.app_settings.workspace.layout == WorkspaceTabLayout::Top
                && v.dialogs
                    .last()
                    .and_then(|d| d.settings_editor.as_ref())
                    .is_some_and(|ed| {
                        ed.workspace.effect == SwitchEffect::Float && ed.workspace.layout == layout
                    })
        })?,
        "preview did not preserve the saved animation"
    );
    click(
        point(bounds.right() - px(54.), bounds.bottom() + px(20.)),
        cx,
    )?;
    wait(cx, 260).await;
    ensure!(
        view.update(cx, |v, _| {
            v.app_settings.workspace.effect == SwitchEffect::Float
                && v.app_settings.workspace.layout == layout
                && crate::settings::WorkspacePreferences::load(&v.host.root)
                    == v.app_settings.workspace
        })?,
        "animation was not persisted"
    );
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    })?;
    wait(cx, 300).await;
    let grid = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| v.env.pane()?.grid)?
            .context("missing live grid")
    };
    if sidebar {
        super::drag::sidebar(handle, view, cx).await?;
        // Switch back at minimum size. Layout changes must preserve the PTY,
        // selected workspace and animation, even when the sidebar is folded.
        let (id, generation, scroll) = view
            .update(cx, |v, cx| {
                v.settings_at(1, cx);
                let ed = v.dialogs.last()?.settings_editor.as_ref()?;
                Some((
                    v.env.doc.active_workspace_id.clone(),
                    v.terminal()?.generation,
                    ed.detail_scroll.clone(),
                ))
            })?
            .context("missing sidebar appearance settings")?;
        wait(cx, 320).await;
        let bounds = scroll.bounds();
        ensure!(bounds.size.height > px(0.) && scroll.max_offset().y == px(0.));
        click(
            point(
                bounds.left() + bounds.size.width * 0.25,
                bounds.bottom() - px(112.),
            ),
            cx,
        )?;
        wait(cx, 120).await;
        ensure!(
            view.update(cx, |v, _| {
                v.tab_ui.is_sidebar()
                    && v.dialogs
                        .last()
                        .and_then(|d| d.settings_editor.as_ref())
                        .is_some_and(|ed| ed.workspace.layout == WorkspaceTabLayout::Top)
            })?,
            "top layout preview not reachable at minimum size"
        );
        click(
            point(bounds.right() - px(54.), bounds.bottom() + px(20.)),
            cx,
        )?;
        wait(cx, 300).await;
        ensure!(
            view.update(cx, |v, _| !v.tab_ui.is_sidebar()
                && v.env.doc.active_workspace_id == id
                && v.terminal().is_some_and(|s| s.generation == generation)
                && v.app_settings.workspace.effect == SwitchEffect::Float
                && crate::settings::WorkspacePreferences::load(&v.host.root)
                    == v.app_settings.workspace)?,
            "restoring top tabs disturbed the active workspace or preferences"
        );
        return Ok(());
    }
    let single = grid(cx)?;
    view.update(cx, |v, cx| {
        v.change(Action::Add, cx);
        v.split(SplitDirection::Horizontal, cx);
        v.split(SplitDirection::Vertical, cx);
    })?;
    tui::until(view, cx, "second workspace", |_| true).await?;
    wait(cx, 750).await;
    let second = view.update(cx, |v, _| v.env.doc.active_workspace_id.clone())?;
    let split = grid(cx)?;
    ensure!(first != second && single.size() != split.size());
    for (id, baseline) in [(first.clone(), single), (second, split)] {
        view.update(cx, |v, cx| v.change(Action::Switch(id), cx))?;
        // Sample the fade, the viewport expansion and the handoff to steady
        // rendering. Neither the cell metrics nor the PTY bounds may change.
        for _ in 0..15 {
            wait(cx, 32).await;
            ensure!(grid(cx)? == baseline, "depth animation moved the live grid");
        }
        wait(cx, 360).await;
        ensure!(!view.update(cx, |v, _| v.stage_motion.is_animating())?);
        ensure!(grid(cx)? == baseline);
    }
    view.update(cx, |v, cx| {
        cx.set_reduce_motion(true);
        v.change(Action::Switch(first), cx);
    })?;
    wait(cx, 100).await;
    ensure!(view.update(cx, |v, _| !v.stage_motion.is_animating())?);

    // The saved choice must remain visible even at the smallest window size.
    handle.update(cx, |_, w, _| w.resize(size(px(520.), px(410.))))?;
    let (effect, scroll) = view
        .update(cx, |v, cx| {
            v.settings_at(1, cx);
            let ed = v.dialogs.last()?.settings_editor.as_ref()?;
            Some((ed.workspace.effect, ed.detail_scroll.clone()))
        })?
        .context("appearance did not reopen")?;
    wait(cx, 260).await;
    ensure!(effect == SwitchEffect::Float);
    ensure!(scroll.bounds().size.height > px(0.) && scroll.max_offset().y == px(0.));
    Ok(())
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "首个终端", |_| true).await?;
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    let hover = |position, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    ..Default::default()
                }),
                cx,
            )
        })
    };
    let grid = |cx: &mut AsyncApp| view.update(cx, |v, _| v.env.pane()?.grid.map(|g| g.bounds));
    let baseline = grid(cx)?.context("missing terminal bounds")?;
    wait(cx, 450).await;
    // Exercise both the ordinary and the rich hover-tip paths, with no global input.
    for x in [
        baseline.right() - px(175.),
        baseline.left() + px(127.),
        baseline.center().x,
    ] {
        hover(point(x, baseline.top() - px(20.)), cx)?;
        wait(cx, 180).await;
    }
    let menu_at = point(baseline.center().x, baseline.top());
    let selected = |label: &str, cx: &mut AsyncApp| {
        view.update(cx, |v, _| {
            v.popover
                .as_ref()
                .and_then(|menu| menu.items.get(menu.selected))
                .is_some_and(|item| item.label == label)
        })
    };
    for theme in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
        hover(menu_at, cx)?;
        view.update(cx, |v, cx| {
            cx.set_reduce_motion(false);
            v.app_settings.appearance.theme = theme;
            v.context_menu(cx);
        })?;
        wait(cx, 230).await;
        ensure!(selected("粘贴", cx)?, "unexpected default menu item");
        let second_row = size::MENU_HEADER + size::MENU_PADDING + 1.5 * size::MENU_ROW;
        hover(menu_at + point(px(size::MENU_ROW), px(second_row)), cx)?;
        wait(cx, 230).await;
        ensure!(selected("全选", cx)?, "hover did not move menu selection");
        key("down", cx)?;
        ensure!(selected("查找", cx)?, "keyboard ignored hovered item");
        key("enter", cx)?;
        wait(cx, 230).await;
        ensure!(
            view.update(cx, |v, _| v.search_query().is_some())?,
            "Enter did not activate Find"
        );
        key("escape", cx)?;
        wait(cx, 45).await;
        view.update(cx, |v, cx| v.toggle_search(cx))?;
        wait(cx, 190).await;
        ensure!(
            view.update(cx, |v, _| v.search_query().is_some())?,
            "reopen lost search"
        );
        key("escape", cx)?;
        let count = Rc::new(Cell::new(0));
        let runs = count.clone();
        view.update(cx, |v, cx| {
            v.open_popover(
                Popover::new(point(px(162.), px(80.)))
                    .item("settings", "系统设置", move |v, _, cx| {
                        runs.set(runs.get() + 1);
                        v.settings(cx)
                    })
                    .item("help", "关于", |v, _, cx| v.about(cx)),
                cx,
            );
        })?;
        wait(cx, 230).await;
        key("enter", cx)?;
        ensure!(count.get() == 1);
        ensure!(view.update(cx, |v, _| {
            v.popover.is_none()
                && v.closing_popovers
                    .last()
                    .is_some_and(|p| p.items.len() == 2)
        })?);
        wait(cx, 300).await;
        for delta in [1, 1, -1] {
            view.update(cx, |v, cx| -> Result<()> {
                v.dialogs
                    .last_mut()
                    .and_then(|d| d.settings_editor.as_mut())
                    .context("settings not opened")?
                    .step_tab(delta);
                cx.notify();
                Ok(())
            })??;
            wait(cx, 100).await;
        }
        wait(cx, 200).await;
        view.update(cx, |v, cx| {
            v.show(
                Dialog::new("确认更改")
                    .description("返回设置后继续编辑。")
                    .footer()
                    .action("close", "取消", |_, _, _, _| {})
                    .primary_action("check", "确认", |_, _, _, _| {}),
                cx,
            )
        })?;
        wait(cx, 290).await;
        key("escape", cx)?;
        ensure!(view.update(cx, |v, _| v.dialogs.len() == 1
            && !v.dialogs[0].closing
            && !v.scrim.hidden()
            && v.closing_dialogs.len() == 1)?);
        wait(cx, 250).await;
        key("escape", cx)?;
        wait(cx, 260).await;
        ensure!(
            view.update(cx, |v, _| v.scrim.hidden()
                && v.dialogs.is_empty()
                && v.closing_dialogs.is_empty()
                && v.closing_popovers.is_empty())?,
            "exit did not settle"
        );
        view.update(cx, |v, cx| {
            v.new_rule(v.env.active().to_owned(), "probe".into(), cx)
        })?;
        wait(cx, 210).await;
        key("escape", cx)?;
        wait(cx, 240).await;
        ensure!(
            grid(cx)? == Some(baseline),
            "grid moved during {theme:?} transitions"
        );
        eprintln!("GPUI motion {theme:?} passed");
    }
    managers(view, cx).await?;
    view.update(cx, |v, cx| v.about(cx))?;
    wait(cx, 100).await;
    key("escape", cx)?;
    view.update(cx, |_, cx| cx.set_reduce_motion(true))?;
    wait(cx, 80).await;
    ensure!(view.update(cx, |v, _| v.closing_dialogs.is_empty() && v.scrim.hidden())?);
    view.update(cx, |v, cx| {
        v.settings(cx);
        v.close_top_dialog(cx);
        v.open_picker(cx);
        v.close_popover(cx);
    })?;
    ensure!(view.update(cx, |v, _| v.closing_dialogs.is_empty()
        && v.closing_popovers.is_empty())?);
    eprintln!("GPUI motion reduced motion passed");
    Ok(())
}

// Exercise manager tabs without reading an account, a credential, or a real repository.
async fn managers(view: &WeakEntity<Workbench>, cx: &mut AsyncApp) -> Result<()> {
    use crate::{
        panels::git::preview::{GitPreviewDialog, PreviewEntry},
        profiles::manager::{ConnectionEditor, EditorTab},
        vault::editor::{CredentialManager, VaultMode},
    };
    use qterm_runtime::account::{profiles::Directory, vault::Kind};
    let directory = Directory {
        profiles: vec![],
        groups: vec![],
        credentials: None,
    };
    view.update(cx, |v, cx| {
        v.show(
            Dialog::new("连接管理")
                .connection_editor(ConnectionEditor::open_new(Rc::new(directory))),
            cx,
        )
    })?;
    wait(cx, 220).await;
    for tab in [EditorTab::Auth, EditorTab::Jump, EditorTab::Basic] {
        view.update(cx, |v, cx| -> Result<()> {
            v.dialogs
                .last_mut()
                .and_then(|d| d.connection_editor.as_mut())
                .context("connection manager closed")?
                .select_tab(tab);
            cx.notify();
            Ok(())
        })??;
        wait(cx, 100).await;
    }
    view.update(cx, |v, cx| {
        v.close_top_dialog(cx);
        v.show(
            Dialog::new("凭证管理").credential_manager(CredentialManager::open(
                VaultMode::Unlocked,
                vec![],
                None,
            )),
            cx,
        );
    })?;
    wait(cx, 230).await;
    for kind in [Kind::Password, Kind::PrivateKey] {
        view.update(cx, |v, cx| -> Result<()> {
            v.dialogs
                .last_mut()
                .and_then(|d| d.credential_manager.as_mut())
                .context("credential manager closed")?
                .start_create(kind);
            cx.notify();
            Ok(())
        })??;
        wait(cx, 200).await;
    }
    view.update(cx, |v, cx| {
        v.close_top_dialog(cx);
        v.show(
            Dialog::new("预览 Git 更改").git_preview_dialog(GitPreviewDialog {
                block_id: v.env.active().to_owned(),
                repository_name: "demo".into(),
                commit_subject: None,
                env_title: v.env.title().to_owned(),
                entries: vec![PreviewEntry {
                    path: "src/main.rs".into(),
                    original_path: None,
                    status: "M".into(),
                    staged: false,
                    conflict: false,
                    revision: None,
                }],
                selected: 0,
                files_expanded: false,
                drawer_motion: Default::default(),
                loading: false,
                error: None,
                diff: None,
                scroll: gpui::ListState::new(0, gpui::ListAlignment::Top, px(240.)),
                request_id: 0,
            }),
            cx,
        );
    })?;
    wait(cx, 230).await;
    for expanded in [true, false, true, false] {
        view.update(cx, |v, cx| -> Result<()> {
            let preview = v
                .dialogs
                .last_mut()
                .and_then(|d| d.git_preview_dialog.as_mut())
                .context("preview closed")?;
            preview.files_expanded = expanded;
            cx.notify();
            Ok(())
        })??;
        wait(cx, 80).await;
    }
    wait(cx, 160).await;
    ensure!(
        view.update(cx, |v, _| v
            .dialogs
            .last()
            .and_then(|d| d.git_preview_dialog.as_ref())
            .is_some_and(|p| p.drawer_motion.hidden()))?,
        "drawer failed to settle"
    );
    view.update(cx, |v, cx| v.close_top_dialog(cx))?;
    wait(cx, 220).await;
    eprintln!("GPUI motion managers and drawer passed");
    Ok(())
}
