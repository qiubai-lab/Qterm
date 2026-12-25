//! Tauri-faithful ServerManager state (`src/remoteRuntime/ServerManager.tsx`).
use crate::dialogs::Field;
use gpui::ScrollHandle;
use qterm_runtime::servers::Entry;

pub struct ServerManager {
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub endpoint_field: Field,
    pub name_field: Field,
    pub active_field: usize,
    pub busy: bool,
    pub status: Option<(String, bool)>,
    pub pages: crate::ui::transition::Switch<Option<usize>>,
    pub stage_dir: f32,
    pub list_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
}

impl ServerManager {
    pub fn open(entries: Vec<Entry>, initial_new: bool, preferred_origin: Option<&str>) -> Self {
        let selected = if initial_new || entries.is_empty() {
            None
        } else {
            preferred_origin
                .and_then(|o| entries.iter().position(|e| e.origin == o))
                .or(Some(0))
        };
        let (endpoint, name) = selected
            .and_then(|i| entries.get(i))
            .map_or((String::new(), String::new()), |e| {
                (e.origin.clone(), e.name.clone())
            });
        Self {
            entries,
            selected,
            endpoint_field: Field::new("服务器地址", endpoint, false).required(),
            name_field: Field::new("显示名称", name, false),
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
        let (endpoint, name) = self
            .selected_entry()
            .map_or((String::new(), String::new()), |e| {
                (e.origin.clone(), e.name.clone())
            });
        self.endpoint_field = Field::new("服务器地址", endpoint, false).required();
        self.name_field = Field::new("显示名称", name, false);
        self.active_field = 0;
        self.status = None;
    }

    pub fn current_field_mut(&mut self, endpoint_locked: bool) -> Option<&mut Field> {
        match self.active_field {
            0 if !endpoint_locked => Some(&mut self.endpoint_field),
            _ => Some(&mut self.name_field),
        }
    }

    pub fn cycle_field(&mut self, endpoint_locked: bool) {
        if endpoint_locked {
            self.active_field = 1;
        } else {
            self.active_field = (self.active_field + 1) % 2;
        }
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
