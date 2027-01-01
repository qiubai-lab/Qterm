//! A device-local index of remote tabs. Only an authenticated server supplies
//! layouts, sessions and the active workspace. Cached rows are never runnable.
use crate::workbench::Workbench;
use gpui::Context;
use qterm_core::{
    domain::workspace::WorkspaceDocument, infrastructure::persistence::configuration_gate,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use uuid::Uuid;

const FILE: &str = "remote-workspaces-gpui.json";
const MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Summary {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Group {
    // Runtime identity changes on each login so callbacks from the previous
    // connection cannot mutate the new environment.
    #[serde(skip, default = "Uuid::new_v4")]
    pub id: Uuid,
    pub origin: String,
    pub workspaces: Vec<Summary>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Index {
    schema_version: u8,
    groups: Vec<Group>,
}

impl Index {
    fn read(root: &Path) -> io::Result<Self> {
        let path = root.join("device").join(FILE);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    schema_version: 1,
                    groups: Vec::new(),
                });
            }
            Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => {}
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
        let index: Self = serde_json::from_reader(fs::File::open(path)?.take(MAX_BYTES))?;
        let mut origins = HashSet::new();
        if index.schema_version != 1
            || index.groups.iter().any(|group| {
                let mut ids = HashSet::new();
                !origins.insert(&group.origin)
                    || !qterm_client::endpoint(&group.origin, true)
                        .is_ok_and(|url| url.origin().ascii_serialization() == group.origin)
                    || group.workspaces.is_empty()
                    || group.workspaces.iter().any(|w| {
                        w.id.is_empty()
                            || w.id.len() > 128
                            || w.id.chars().any(|c| c.is_control() || c.is_whitespace())
                            || !ids.insert(&w.id)
                            || w.name.trim().is_empty()
                            || w.name.chars().count() > 80
                            || w.name.chars().any(char::is_control)
                    })
            })
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(index)
    }

    fn write(&self, root: &Path) -> io::Result<()> {
        let dir = root.join("device");
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut temp, self)?;
        if temp.as_file().metadata()?.len() > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        temp.persist(dir.join(FILE))?;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct RemoteTabs {
    pub groups: Vec<Group>,
    // Blocking writes may start out of order, including during shutdown.
    generation: Arc<AtomicU64>,
    read_only: bool,
}

impl RemoteTabs {
    pub(super) fn bind(&mut self, origin: &str, id: Uuid) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.origin == origin) {
            group.id = id;
        } else {
            self.groups.push(Group {
                id,
                origin: origin.into(),
                workspaces: Vec::new(),
            });
        }
    }

    fn snapshot(&self) -> Index {
        Index {
            schema_version: 1,
            groups: self
                .groups
                .iter()
                .filter(|g| !g.workspaces.is_empty())
                .cloned()
                .collect(),
        }
    }

    fn update(&mut self, id: Uuid, doc: &WorkspaceDocument) -> bool {
        let Some(group) = self.groups.iter_mut().find(|g| g.id == id) else {
            return false;
        };
        if group
            .workspaces
            .iter()
            .map(|w| (&w.id, w.name.as_str()))
            .eq(doc.workspaces.iter().map(|w| (&w.id, w.name.trim())))
        {
            return false;
        }
        group.workspaces = doc
            .workspaces
            .iter()
            .map(|w| Summary {
                id: w.id.clone(),
                name: w.name.trim().to_owned(),
            })
            .collect();
        true
    }
}

impl Workbench {
    pub(crate) fn restore_remote_tabs(&mut self) {
        match Index::read(&self.host.root) {
            Ok(index) => self.remote_tabs.groups = index.groups,
            Err(_) => {
                self.remote_tabs.read_only = true;
                self.notice
                    .get_or_insert("远程工作区记录读取失败，已保留原文件".into());
            }
        }
        if !self.remote_tabs.groups.is_empty() {
            match self.host.saved_servers() {
                Ok(entries) => self.sync_server_colors(&entries),
                Err(error) => {
                    self.notice.get_or_insert(error);
                }
            }
        }
    }

    pub(super) fn remember_remote_tabs(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(env) = std::iter::once(&self.env)
            .chain(&self.parked)
            .find(|e| e.id == id)
        else {
            return;
        };
        if env.remote.is_some()
            && env.queue.as_ref().is_some_and(|q| !q.pending())
            && self.remote_tabs.update(id, &env.doc)
        {
            self.save_remote_tabs(cx);
        }
    }

    pub(crate) fn remove_remote_tabs(&mut self, origin: &str, cx: &mut Context<Self>) {
        let groups = &mut self.remote_tabs.groups;
        let before = groups.len();
        groups.retain(|g| g.origin != origin);
        if groups.len() != before {
            self.save_remote_tabs(cx);
            cx.notify();
        }
    }

    fn save_remote_tabs(&mut self, cx: &mut Context<Self>) {
        if self.remote_tabs.read_only {
            return;
        }
        let index = self.remote_tabs.snapshot();
        let generation = self.remote_tabs.generation.clone();
        let version = generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.io(
            cx,
            move |host| {
                let _guard = configuration_gate::lock();
                if generation.load(Ordering::Relaxed) == version {
                    index
                        .write(&host.root)
                        .map_err(|_| "远程工作区记录保存失败")?;
                }
                Ok(())
            },
            |_, (), _| {},
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::model::{self, Action};

    #[test]
    fn restart_preserves_server_and_tab_order_without_persisting_layouts() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("device")).unwrap();
        assert!(Index::read(root.path()).unwrap().groups.is_empty());
        let mut tabs = RemoteTabs::default();
        let [a, b, waiting] = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        tabs.bind("https://a.test", a);
        tabs.bind("https://b.test", b);
        tabs.bind("https://waiting.test", waiting);
        let mut doc = model::initial();
        let first = doc.active_workspace_id.clone();
        model::apply(&mut doc, Action::Rename(first.clone(), "网关".into())).unwrap();
        // The two origins share a workspace ID and complete in reverse order.
        assert!(tabs.update(b, &doc));
        assert!(tabs.update(a, &doc));
        model::apply(&mut doc, Action::Add).unwrap();
        let second = doc.active_workspace_id.clone();
        model::apply(&mut doc, Action::Rename(second.clone(), "开发".into())).unwrap();
        model::apply(&mut doc, Action::Reorder(second.clone(), first.clone())).unwrap();
        assert!(tabs.update(a, &doc));
        model::apply(&mut doc, Action::Switch(first.clone())).unwrap();
        assert!(!tabs.update(a, &doc));
        tabs.snapshot().write(root.path()).unwrap();
        let raw = fs::read(root.path().join("device").join(FILE)).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&raw).unwrap(),
            serde_json::json!({
                "schemaVersion": 1,
                "groups": [
                    {"origin": "https://a.test", "workspaces": [
                        {"id": second, "name": "开发"}, {"id": first, "name": "网关"}
                    ]},
                    {"origin": "https://b.test", "workspaces": [{"id": first, "name": "网关"}]}
                ]
            })
        );
        let mut restored = RemoteTabs {
            groups: Index::read(root.path()).unwrap().groups,
            ..Default::default()
        };
        let rebound = Uuid::new_v4();
        restored.bind("https://a.test", rebound);
        assert_eq!(restored.groups.len(), 2);
        assert_eq!(restored.groups[0].id, rebound);
        assert_ne!(restored.groups[1].id, b);
        model::apply(&mut doc, Action::CloseTab(first)).unwrap();
        assert!(!restored.update(a, &doc));
        assert!(restored.update(rebound, &doc));
        assert_eq!(restored.groups[0].workspaces[0].id, second);
        assert_eq!(restored.groups[1].workspaces[0].name, "网关");
    }

    #[test]
    fn invalid_or_ambiguous_records_do_not_become_connection_targets() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("device")).unwrap();
        let path = root.path().join("device").join(FILE);
        let tab = serde_json::json!({"id": "one", "name": "网关"});
        let group = serde_json::json!({"origin": "https://a.test", "workspaces": [tab]});
        for invalid in [
            serde_json::json!({"schemaVersion": 2, "groups": [group]}),
            serde_json::json!({"schemaVersion": 1, "groups": [group, group]}),
            serde_json::json!({"schemaVersion": 1, "groups": [
                {"origin": "https://a.test", "workspaces": [tab, tab]}
            ]}),
            serde_json::json!({"schemaVersion": 1, "groups": [
                {"origin": "https://user@a.test", "workspaces": [tab]}
            ]}),
        ] {
            let bytes = serde_json::to_vec(&invalid).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(Index::read(root.path()).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}
