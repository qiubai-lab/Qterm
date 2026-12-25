use crate::{dialogs::Dialog, workbench::Workbench, workspace::model::Action};
use gpui::Context;
use std::ops::Range;

/// Reserve window controls and a draggable region before fitting the tabs.
/// Keep the active tab visible and let the picker reach off-screen workspaces.
pub struct Strip {
    pub visible: Range<usize>,
    pub tab_width: f32,
    pub compact_origin: bool,
}

impl Strip {
    pub fn new(width: f32, origin: bool, count: usize, active: usize) -> Self {
        let controls = if cfg!(windows) {
            96.
        } else if cfg!(target_os = "macos") {
            80.
        } else {
            0.
        };
        let compact_origin = width < 810.;
        let origin_width = match (origin, compact_origin) {
            (false, _) => 0.,
            (true, true) => 32.,
            (true, false) => 214.,
        };
        let available = (width - controls - 154. - origin_width).max(80.);
        let slots = if available < count as f32 * 100. {
            (((available - 32.) / 100.) as usize).max(1).min(count)
        } else {
            count
        };
        let picker = if slots < count { 32. } else { 0. };
        let first = active.saturating_sub(slots / 2).min(count - slots);
        Self {
            visible: first..first + slots,
            tab_width: ((available - picker) / slots.max(1) as f32 - 4.).clamp(44., 138.),
            compact_origin,
        }
    }
}

impl Workbench {
    pub fn workspace_picker(&mut self, cx: &mut Context<Self>) {
        if self.env.locked {
            return;
        }
        let mut dialog = Dialog::new("切换工作区");
        for w in &self.env.doc.workspaces {
            let id = w.id.clone();
            let icon = if self.env.doc.active_workspace_id == id {
                "check"
            } else {
                "workspace"
            };
            dialog = dialog.action(icon, w.name.clone(), move |v, _, _, cx| {
                v.change(Action::Switch(id), cx)
            });
        }
        self.show(dialog, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::Strip;
    #[test]
    fn selected_tab_is_kept_on_screen_for_all_positions() {
        for n in 1..=10 {
            for current in 0..n {
                for width in [520., 620., 810., 1120., 1919.] {
                    for remote in [true, false] {
                        let strip = Strip::new(width, remote, n, current);
                        assert!(strip.visible.contains(&current));
                        assert!(strip.visible.end <= n);
                        assert!((96.0..=138.).contains(&strip.tab_width));
                        if width > 1900. {
                            assert_eq!(strip.visible, 0..n)
                        }
                    }
                }
            }
        }
    }
}
