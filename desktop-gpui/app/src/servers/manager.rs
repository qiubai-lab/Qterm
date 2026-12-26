//! ServerManager state.
use crate::dialogs::Field;
use gpui::ScrollHandle;
use qterm_runtime::servers::Entry;

pub struct ServerManager {
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub endpoint_field: Field,
    pub name_field: Field,
    pub icon_color: Option<u32>,
    pub active_field: usize,
    pub busy: bool,
    pub status: Option<(String, bool)>,
    pub pages: crate::ui::transition::Switch<Option<usize>>,
    pub stage_dir: f32,
    pub list_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
}

impl ServerManager {
    pub(super) fn fields(entry: Option<&Entry>) -> (Field, Field) {
        let endpoint = entry.map(|e| e.origin.clone()).unwrap_or_default();
        let name = entry.map(|e| e.name.clone()).unwrap_or_default();
        (
            Field::new("服务器地址", endpoint, false).required(),
            Field::new("显示名称", name, false),
        )
    }

    pub fn open(entries: Vec<Entry>, initial_new: bool, preferred_origin: Option<&str>) -> Self {
        let selected = if initial_new || entries.is_empty() {
            None
        } else {
            preferred_origin
                .and_then(|o| entries.iter().position(|e| e.origin == o))
                .or(Some(0))
        };
        let entry = selected.and_then(|i| entries.get(i));
        let (endpoint_field, name_field) = Self::fields(entry);
        Self {
            icon_color: entry.and_then(|e| e.icon_color),
            entries,
            selected,
            endpoint_field,
            name_field,
            active_field: 0,
            busy: false,
            status: None,
            pages: Default::default(),
            stage_dir: 0.0,
            list_scroll: Default::default(),
            detail_scroll: Default::default(),
        }
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        self.selected.and_then(|i| self.entries.get(i))
    }

    pub fn select(&mut self, index: Option<usize>) {
        let prev = self.selected;
        self.stage_dir = match (prev, index) {
            (Some(a), Some(b)) if b < a => -1.0,
            _ => 1.0,
        };
        self.selected = index.filter(|&i| i < self.entries.len());
        (self.endpoint_field, self.name_field) = Self::fields(self.selected_entry());
        self.icon_color = self.selected_entry().and_then(|e| e.icon_color);
        self.active_field = 0;
        self.status = None;
    }

    pub fn current_field_mut(&mut self, endpoint_locked: bool) -> Option<&mut Field> {
        match self.active_field {
            0 if !endpoint_locked => Some(&mut self.endpoint_field),
            0 | 1 => Some(&mut self.name_field),
            _ => None,
        }
    }

    pub const COLOR_FIELD: usize = 2;

    pub fn cycle_field(&mut self, endpoint_locked: bool, reverse: bool) {
        let first = usize::from(endpoint_locked);
        self.active_field = match (self.active_field, reverse) {
            (i, true) if i <= first => Self::COLOR_FIELD,
            (i, true) => i - 1,
            (Self::COLOR_FIELD, false) => first,
            (i, false) => i + 1,
        };
    }

    pub fn is_insecure_http(endpoint: &str) -> bool {
        endpoint.trim().to_ascii_lowercase().starts_with("http://")
    }
}

#[cfg(test)]
mod tests {
    use super::ServerManager;
    use qterm_runtime::servers::Entry;

    fn sample_entries() -> Vec<Entry> {
        vec![
            Entry::new("开发服务器", "https://dev.example.com").unwrap(),
            Entry::new("测试服", "http://10.0.0.5:8080").unwrap(),
        ]
    }

    #[test]
    fn colors_are_drafts_scoped_to_the_selected_server() {
        let mut entries = sample_entries();
        entries[0].icon_color = Some(0xabc123);
        entries[1].icon_color = Some(0);
        let mut mgr = ServerManager::open(entries, false, Some("http://10.0.0.5:8080"));
        assert_eq!(mgr.icon_color, Some(0));
        mgr.icon_color = None;
        mgr.select(Some(0));
        assert_eq!(mgr.icon_color, Some(0xabc123));
        mgr.select(None);
        assert_eq!(mgr.icon_color, None);
        mgr.select(Some(1));
        assert_eq!(mgr.icon_color, Some(0));
    }

    #[test]
    fn server_manager_selects_first_entry_or_blank_new_mode() {
        let mut mgr = ServerManager::open(sample_entries(), false, None);
        assert_eq!(mgr.selected, Some(0));
        assert_eq!(mgr.name_field.value(), "开发服务器");
        assert!(!ServerManager::is_insecure_http(mgr.endpoint_field.value()));

        mgr.select(Some(1));
        assert_eq!(mgr.selected, Some(1));
        assert!(ServerManager::is_insecure_http(mgr.endpoint_field.value()));
        assert_eq!(mgr.stage_dir, 1.0);

        mgr.select(None);
        assert_eq!(mgr.selected, None);
        assert!(mgr.endpoint_field.value().is_empty());
        assert!(mgr.name_field.value().is_empty());

        let new_mgr = ServerManager::open(sample_entries(), true, None);
        assert_eq!(new_mgr.selected, None);
    }
}
