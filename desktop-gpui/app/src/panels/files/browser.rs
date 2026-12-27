use super::{Files, Workbench};
use crate::workspace::model::Action;
use gpui::{ClipboardItem, Context, KeyDownEvent, ScrollStrategy};
use qterm_protocol::files::Entry;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Column {
    Name,
    Size,
    Modified,
    Permissions,
}

fn natural(mut a: &str, mut b: &str) -> Ordering {
    while !a.is_empty() && !b.is_empty() {
        let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (na, nb) = (digits(a), digits(b));
        let order = if na != 0 && nb != 0 {
            let x = a[..na].trim_start_matches('0');
            let y = b[..nb].trim_start_matches('0');
            a = &a[na..];
            b = &b[nb..];
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            let ca = a.chars().next().unwrap();
            let cb = b.chars().next().unwrap();
            a = &a[ca.len_utf8()..];
            b = &b[cb.len_utf8()..];
            ca.cmp(&cb)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

fn ordered<T: Ord + Copy>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if descending => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        _ => b.is_some().cmp(&a.is_some()),
    }
}

impl Files {
    pub(super) fn sort_by(&mut self, key: Column) {
        self.sort = match self.sort {
            Some((k, descending)) if k == key => (!descending).then_some((key, true)),
            _ => Some((key, false)),
        };
        self.rebuild();
    }

    // Cache virtual row indices between renders. Never sort in the paint callback.
    pub(super) fn rebuild(&mut self) {
        let Some(dir) = self.listing.as_ref() else {
            return;
        };
        let query = self.filter.to_lowercase();
        let entries = &dir.entries;
        self.rows = (0..entries.len())
            .filter(|&i| query.is_empty() || entries[i].name.to_lowercase().contains(&query))
            .collect();
        if let Some((column, desc)) = self.sort {
            let names: Vec<_> = if column == Column::Name {
                entries.iter().map(|e| e.name.to_lowercase()).collect()
            } else {
                vec![]
            };
            self.rows.sort_by(|&i, &j| {
                let (a, b) = (&entries[i], &entries[j]);
                b.is_directory
                    .cmp(&a.is_directory)
                    .then_with(|| match column {
                        Column::Name if desc => natural(&names[j], &names[i]),
                        Column::Name => natural(&names[i], &names[j]),
                        Column::Size => ordered(Some(a.size), Some(b.size), desc),
                        Column::Modified => ordered(a.modified_at, b.modified_at, desc),
                        Column::Permissions => ordered(
                            a.permission_mode.map(|m| m & 0o7777),
                            b.permission_mode.map(|m| m & 0o7777),
                            desc,
                        ),
                    })
            });
        }
        self.selected = self
            .rows
            .iter()
            .filter_map(|&i| self.selected.get(&entries[i].path).cloned())
            .collect();
        self.anchor = self.anchor.take().filter(|p| self.selected.contains(p));
        self.current = self.current.take().filter(|p| self.selected.contains(p));
        if !self.rows.is_empty() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    fn index(&self, path: &str) -> Option<usize> {
        let dir = self.listing.as_ref()?;
        self.rows
            .iter()
            .position(|&row| dir.entries[row].path == path)
    }

    fn current_entry(&self) -> Option<&Entry> {
        let index = self.index(self.current.as_ref()?)?;
        self.listing.as_ref()?.entries.get(self.rows[index])
    }

    pub(super) fn select(&mut self, path: String, additive: bool, range: bool) {
        self.current = Some(path.clone());
        if !additive {
            self.selected.clear();
        }
        if range
            && let Some(start) = self.anchor.as_ref().and_then(|p| self.index(p))
            && let Some(end) = self.index(&path)
            && let Some(dir) = &self.listing
        {
            for &index in &self.rows[start.min(end)..=start.max(end)] {
                self.selected.insert(dir.entries[index].path.clone());
            }
        } else {
            self.anchor = Some(path.clone());
            if !additive || !self.selected.remove(&path) {
                self.selected.insert(path);
            }
        }
    }

    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.current = None;
        self.anchor = None;
    }

    pub(super) fn selected_entries(&self) -> impl Iterator<Item = &Entry> {
        self.rows
            .iter()
            .filter_map(|&row| self.listing.as_ref()?.entries.get(row))
            .filter(|entry| self.selected.contains(&entry.path))
    }

    pub(super) fn selected_paths(&self) -> String {
        self.selected_entries()
            .map(|entry| entry.path.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(super) fn selected_names(&self) -> String {
        self.selected_entries()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Workbench {
    pub(super) fn file_list_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let id = self.env.active().to_owned();
        let Some(files) = self.env.tools.get_mut(&id).map(|s| &mut s.files) else {
            return false;
        };
        let Some(dir) = files.listing.as_ref() else {
            return false;
        };
        if files.image.is_some() || files.editor.is_some() {
            return false;
        }
        let m = e.keystroke.modifiers;
        let cmd = m.control || m.platform;
        let key = e.keystroke.key.as_str();
        match key {
            "a" if cmd => {
                files.selected = files
                    .rows
                    .iter()
                    .map(|&row| dir.entries[row].path.clone())
                    .collect();
            }
            "c" if cmd && !files.selected.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(files.selected_paths()))
            }
            "delete" if !cmd && !m.alt && !m.shift && !files.selected.is_empty() => {
                self.confirm_file_delete(id, cx);
            }
            "f" | "l" if cmd && !m.shift => {
                let path = dir.path.clone();
                self.file_command(id, path, if key == "l" { "edit" } else { "search" }, cx);
            }
            "escape" if !files.filter.is_empty() => {
                files.filter.clear();
                files.rebuild();
            }
            "escape" if !files.selected.is_empty() => files.clear_selection(),
            "up" | "down" | "home" | "end" if !files.rows.is_empty() => {
                let last = files.rows.len() - 1;
                let current = files.current.as_ref().and_then(|p| files.index(p));
                let row = match key {
                    "home" => 0,
                    "end" => last,
                    "up" => current.map_or(last, |i| i.saturating_sub(1)),
                    _ => current.map_or(0, |i| (i + 1).min(last)),
                };
                files.select(
                    dir.entries[files.rows[row]].path.clone(),
                    m.shift && cmd,
                    m.shift,
                );
                files.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            }
            "f10" | "contextmenu" => {
                let target = files
                    .selected_entries()
                    .next()
                    .or_else(|| files.current_entry())
                    .cloned();
                if let Some(entry) = target {
                    self.file_menu(id, entry, self.last_pointer, cx);
                }
            }
            "enter" | "return" | "space" => {
                if let Some(entry) = files.current_entry().cloned() {
                    match key {
                        "space" => files.select(entry.path, cmd, m.shift),
                        _ => self.preview_entry(&id, entry, cx),
                    }
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn click_file(
        &mut self,
        id: &str,
        entry: &Entry,
        e: &gpui::MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.change(Action::Focus(id.to_owned()), cx);
        self.marked.abandon();
        let Some(state) = self.env.tools.get_mut(id) else {
            return;
        };
        let files = &mut state.files;
        files.input = None;
        let multi = e.modifiers.control || e.modifiers.platform;
        let reopen = !entry.is_directory
            && files.selected.len() == 1
            && files.selected.contains(&entry.path);
        files.select(entry.path.clone(), multi, e.modifiers.shift);
        if (e.click_count >= 2 || reopen) && !multi && !e.modifiers.shift {
            self.preview_entry(id, entry.clone(), cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, Entry, Files};
    use qterm_protocol::files::Directory;

    fn files() -> Files {
        let entries = [
            ("file10", Some(3)),
            ("file2", None),
            ("folder", None),
            ("File3", Some(1)),
        ]
        .into_iter()
        .map(|(name, modified_at)| Entry {
            name: name.into(),
            path: name.into(),
            modified_at,
            is_directory: name == "folder",
            is_symlink: false,
            permission_mode: modified_at.map(|n| n as u32),
            size: modified_at.unwrap_or(0),
        })
        .collect();
        let mut files = Files {
            listing: Some(
                Directory {
                    path: "/".into(),
                    entries,
                }
                .into(),
            ),
            ..Default::default()
        };
        files.rebuild();
        files
    }
    #[test]
    fn sorting_cycles_keep_directories_first_and_unknown_values_last() {
        let mut f = files();
        f.sort_by(Column::Name);
        assert_eq!(f.rows, [2, 1, 3, 0]);
        f.sort_by(Column::Name);
        assert_eq!(f.rows, [2, 0, 3, 1]);
        f.sort_by(Column::Name);
        assert_eq!(f.rows, [0, 1, 2, 3]);
        for key in [Column::Modified, Column::Permissions] {
            f.sort_by(key);
            assert_eq!(f.rows, [2, 3, 0, 1]);
            f.sort_by(key);
            assert_eq!(f.rows, [2, 0, 3, 1]);
        }
    }
    #[test]
    fn range_selection_follows_visible_order_and_keeps_original_anchor() {
        let mut f = files();
        f.sort_by(Column::Name);
        f.select("file2".into(), false, false);
        f.select("file10".into(), false, true);
        assert_eq!(f.selected_paths(), "file2\nFile3\nfile10");
        f.select("File3".into(), false, true);
        assert_eq!(f.selected_paths(), "file2\nFile3");
        f.select("folder".into(), true, false);
        f.filter = "FILE".into();
        f.rebuild();
        assert_eq!(f.selected_paths(), "file2\nFile3");
        assert!(f.anchor.is_none());
    }

    #[test]
    fn selection_actions_use_visible_entries_in_order_without_splitting_paths() {
        let mut f = files();
        let dir = std::sync::Arc::get_mut(f.listing.as_mut().unwrap()).unwrap();
        dir.entries[0].path = "/a\nb/file10".into();
        f.sort_by(Column::Name);
        f.select("/a\nb/file10".into(), false, false);
        f.select("folder".into(), true, false);
        f.select("file2".into(), true, false);
        f.filter = "file".into();
        f.rebuild();
        assert_eq!(f.selected_names(), "file2\nfile10");
        assert_eq!(f.selected_paths(), "file2\n/a\nb/file10");
        assert_eq!(
            f.selected_entries()
                .map(|e| e.path.as_str())
                .collect::<Vec<_>>(),
            ["file2", "/a\nb/file10"]
        );
        f.clear_selection();
        assert!(f.selected.is_empty() && f.anchor.is_none() && f.current.is_none());
    }
}
