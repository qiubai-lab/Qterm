use super::Workbench;
use crate::{design::opacity, theme::Theme, ui::tool_with_hint};
use gpui::{prelude::*, *};

// Paths use the target host's syntax, even when the desktop runs on another OS.
fn parent(path: &str) -> Option<&str> {
    let drive = matches!(path.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', ..]);
    let windows = drive || path.starts_with(r"\\");
    let separator = |c| c == '/' || (windows && c == '\\');
    let trimmed = path.trim_end_matches(separator);
    if let Some(unc) = trimmed.strip_prefix(r"\\")
        && unc.split(separator).count() <= 2
    {
        return None;
    }
    let index = trimmed.rfind(separator)?;
    let end = match index {
        0 => 1,
        2 if drive => 3,
        _ => index,
    };
    Some(&trimmed[..end])
}

#[derive(Default)]
pub(super) struct FolderNavigation {
    forward: Vec<String>,
}

impl FolderNavigation {
    pub(super) fn forward(&self) -> Option<&str> {
        self.forward.last().map(String::as_str)
    }

    // Only successful listings change the trail. A refresh or failed request
    // must leave the next child available.
    pub(super) fn arrived(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        if parent(from) == Some(to) {
            self.forward.push(from.to_owned());
        } else if self.forward() == Some(to) {
            self.forward.pop();
        } else {
            self.forward.clear();
        }
    }

    pub(super) fn buttons(
        &self,
        id_prefix: &str,
        current: &str,
        busy: bool,
        t: Theme,
        cx: &mut Context<Workbench>,
        browse: impl Fn(&mut Workbench, String, &mut Context<Workbench>) + Clone + 'static,
    ) -> [Stateful<Div>; 2] {
        [
            ("back", "返回上级目录", parent(current)),
            ("forward", "前进到下级目录", self.forward()),
        ]
        .map(|(name, hint, target)| {
            let button = tool_with_hint(format!("{id_prefix}{name}"), name, "", t, false, hint);
            let Some(path) = target.filter(|_| !busy) else {
                return button.opacity(opacity::DISABLED).cursor(CursorStyle::Arrow);
            };
            let path = path.to_owned();
            let browse = browse.clone();
            button.on_click(cx.listener(move |v, _, _, cx| browse(v, path.clone(), cx)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{FolderNavigation, parent};

    #[test]
    fn parent_uses_target_path_syntax() {
        for (path, expected) in [
            ("/home/me", "/home"),
            ("/foo", "/"),
            (r"/a\b", "/"),
            ("/home/下载/test/", "/home/下载"),
            (r"C:\folder", r"C:\"),
            ("D:/work/repo", "D:/work"),
            (r"\\share\disk\folder", r"\\share\disk"),
        ] {
            assert_eq!(parent(path), Some(expected), "{path}");
        }
    }

    #[test]
    fn roots_and_unresolved_start_paths_have_no_parent() {
        for path in [
            "",
            ".",
            "~",
            "/",
            r"C:\",
            "D:/",
            r"\\",
            r"\\share\disk",
            r"\\share\disk\",
        ] {
            assert_eq!(parent(path), None, "{path}");
        }
    }

    #[test]
    fn back_from_a_direct_jump_ascends_one_level_and_forward_retraces_it() {
        let mut nav = FolderNavigation::default();
        let start = "/Users/demo/Downloads/test";
        nav.arrived("/unrelated", start);
        let up = parent(start).unwrap();
        assert_eq!(up, "/Users/demo/Downloads");
        nav.arrived(start, up);
        let top = parent(up).unwrap();
        nav.arrived(up, top);
        nav.arrived(top, top);
        assert_eq!(nav.forward(), Some(up));
        nav.arrived(top, up);
        assert_eq!(nav.forward(), Some(start));
        nav.arrived(up, start);
        assert_eq!(nav.forward(), None);
    }

    #[test]
    fn opening_another_branch_discards_the_entire_forward_trail() {
        let mut nav = FolderNavigation::default();
        nav.arrived("/a/b", "/a");
        nav.arrived("/a", "/");
        nav.arrived("/", "/other");
        assert_eq!(nav.forward(), None);
        nav.arrived("/other", "/");
        assert_eq!(nav.forward(), Some("/other"));
    }
}
