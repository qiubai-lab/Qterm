use crate::{
    popover::Popover,
    ui::{HoverTipExt, icon},
    workbench::Workbench,
    workspace::{
        close::closable,
        model::{self, Action},
    },
};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::{LayoutNode, SplitDirection};
use qterm_runtime::{Edit, Phase};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Search,
    Clear,
    Git,
    Files,
    Network,
    Horizontal,
    Vertical,
    More,
    Float,
    Restore,
    Close,
}
use Command::*;

// Only the surface hosting the live grid can search or clear its output.
fn secondary(floating: bool) -> impl Iterator<Item = Command> {
    [Search, Clear]
        .into_iter()
        .filter(move |_| !floating)
        .chain([Git, Files, Network, Horizontal, Vertical])
}

impl Command {
    fn meta(self) -> (&'static str, &'static str) {
        match self {
            Search => ("search", "搜索终端输出"),
            Clear => ("clear", "清除终端缓冲区"),
            Git => ("git", "打开仓库管理"),
            Files => ("files", "打开终端文件夹"),
            Network => ("network", "打开网络窗口"),
            Horizontal => ("splitHorizontal", "左右分割"),
            Vertical => ("splitVertical", "上下分割"),
            More => ("more", "更多终端操作"),
            Float => ("pictureInPicture", "悬浮终端"),
            Restore => ("exitPictureInPicture", "还原终端"),
            Close => ("close", "关闭终端"),
        }
    }
    fn disabled(self, v: &Workbench, id: &str) -> Option<&'static str> {
        match self {
            Float if v.env.panes.get(id).and_then(|p| p.viewer()).is_none() => {
                Some("连接终端后可用")
            }
            Git | Files
                if !v
                    .env
                    .panes
                    .get(id)
                    .and_then(|p| p.session.as_ref())
                    .is_some_and(|s| s.status().phase == Phase::Ready) =>
            {
                Some("连接终端后可用")
            }
            Network
                if !matches!(
                    model::lookup(&v.env.doc, id),
                    Some(LayoutNode::Terminal {
                        profile_id: Some(_),
                        ..
                    })
                ) =>
            {
                Some("本地终端无法创建网络窗口")
            }
            Close if !closable(&v.env.doc, id) => Some("工作区需保留一个终端"),
            _ => None,
        }
    }
    fn run(self, v: &mut Workbench, window: &Window, cx: &mut Context<Workbench>) {
        if self.disabled(v, v.env.active()).is_some() || v.env.locked || !v.dialogs.is_empty() {
            return;
        }
        match self {
            Search => v.toggle_search(cx),
            Clear => v.edit(Edit::Clear),
            Git => v.open_tool("git", cx),
            Files => v.open_tool("files", cx),
            Network => v.open_tool("network", cx),
            Horizontal => v.split(SplitDirection::Horizontal, cx),
            Vertical => v.split(SplitDirection::Vertical, cx),
            Float => v.float_terminal(window, cx),
            Restore => v.dock_floating_terminal(cx),
            More => {
                let mut menu = Popover::new(v.last_pointer).width(214.);
                let floating = v.env.pane().is_some_and(|p| p.floating.is_some());
                for cmd in secondary(floating) {
                    let (name, label) = cmd.meta();
                    if cmd.disabled(v, v.env.active()).is_none() {
                        menu = menu.item(name, label, move |v, w, cx| cmd.run(v, w, cx));
                    }
                }
                v.open_popover(menu, cx)
            }
            Close => v.close_panel(cx),
        }
    }
}

fn commands(compact: bool, floating: bool) -> impl Iterator<Item = Command> {
    secondary(floating)
        .filter(move |_| !compact)
        .chain(compact.then_some(More))
        .chain([if floating { Restore } else { Float }, Close])
}

fn action_bar() -> Div {
    div().flex().flex_shrink_0().items_center().gap(px(1.))
}

fn action_button(name: &'static str, color: u32) -> Div {
    div()
        .size(px(23.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(name, 13., color))
}

pub(super) fn snapshot_actions(compact: bool, t: crate::theme::Theme) -> Div {
    action_bar().children(commands(compact, false).map(|cmd| action_button(cmd.meta().0, t.icon)))
}

impl Workbench {
    pub(super) fn header_actions(
        &self,
        id: &str,
        compact: bool,
        searching: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let mut bar = action_bar();
        let floating = self.env.panes.get(id).is_some_and(|p| p.floating.is_some());
        for cmd in commands(compact, floating) {
            let (name, label) = cmd.meta();
            let disabled = cmd.disabled(self, id);
            let selected = searching && cmd == Search;
            let mut hint = disabled.unwrap_or(label).to_owned();
            if disabled.is_none()
                && matches!(cmd, Files | Git)
                && let Some(cwd) = self
                    .env
                    .panes
                    .get(id)
                    .and_then(|p| p.session.as_ref())
                    .and_then(|s| s.status().cwd)
            {
                hint = format!("{label} · {cwd}");
            }
            let block = id.to_owned();
            let color = if disabled.is_some() {
                t.text_disabled
            } else if selected {
                t.accent
            } else {
                t.icon
            };
            bar = bar.child(
                action_button(name, color)
                    .id(SharedString::from(format!("{block}-{name}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .hover_tip(hint, t)
                    .when(selected, |d| d.bg(rgb(t.selection_surface)))
                    .when(disabled.is_none(), |d| {
                        d.cursor_pointer()
                            .hover(move |s| {
                                s.bg(rgb(if cmd == Close { t.danger_bg } else { t.hover }))
                            })
                            .active(move |s| s.bg(rgb(t.selection_surface)))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.change(Action::Focus(block.clone()), cx);
                                if v.env.active() == block {
                                    cmd.run(v, w, cx)
                                }
                            }))
                    }),
            );
        }
        bar
    }

    pub(crate) fn contextual_tools(&self, mut menu: Popover) -> Popover {
        for cmd in [Files, Git, Network] {
            if cmd.disabled(self, self.env.active()).is_none() {
                let (name, label) = cmd.meta();
                menu = menu.item(name, label, move |v, w, cx| cmd.run(v, w, cx));
            }
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::{Command::*, commands, secondary};

    #[test]
    fn placeholder_keeps_workspace_actions_and_swaps_float_for_restore() {
        assert_eq!(
            commands(false, true).collect::<Vec<_>>(),
            [Git, Files, Network, Horizontal, Vertical, Restore, Close]
        );
        assert_eq!(
            commands(true, true).collect::<Vec<_>>(),
            [More, Restore, Close]
        );
        assert_eq!(
            secondary(true).collect::<Vec<_>>(),
            [Git, Files, Network, Horizontal, Vertical]
        );
        assert_eq!(
            commands(true, false).collect::<Vec<_>>(),
            [More, Float, Close]
        );
        assert_eq!(
            commands(false, false).collect::<Vec<_>>(),
            [
                Search, Clear, Git, Files, Network, Horizontal, Vertical, Float, Close
            ]
        );
    }
}
