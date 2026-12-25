use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

use atomic_write_file::AtomicWriteFile;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    domain::workspace::{
        GitTarget, LayoutNode, RecentGitRepository, SplitDirection, Workspace, WorkspaceDocument,
    },
    ports::workspace_repository::{WorkspaceRepository, WorkspaceRepositoryError},
};

mod records;
use records::DocumentRecord;

const SCHEMA_VERSION: u64 = 10;
const MAX_DOCUMENT_BYTES: u64 = 4 * 1024 * 1024;

pub struct JsonWorkspaceRepository {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl JsonWorkspaceRepository {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            write_lock: Mutex::new(()),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, ()>, WorkspaceRepositoryError> {
        self.write_lock
            .lock()
            .map_err(|_| WorkspaceRepositoryError::Io)
    }

    fn load_unlocked(&self) -> Result<Option<WorkspaceDocument>, WorkspaceRepositoryError> {
        match fs::metadata(&self.path) {
            Ok(metadata) if metadata.len() > MAX_DOCUMENT_BYTES => {
                return Err(WorkspaceRepositoryError::CorruptData);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(WorkspaceRepositoryError::Io),
        }
        let bytes = fs::read(&self.path).map_err(|_| WorkspaceRepositoryError::Io)?;
        let mut value: Value =
            serde_json::from_slice(&bytes).map_err(|_| WorkspaceRepositoryError::CorruptData)?;
        if contains_forbidden_field(&value) {
            return Err(WorkspaceRepositoryError::SensitiveField);
        }
        let version = value
            .get("schemaVersion")
            .and_then(Value::as_u64)
            .ok_or(WorkspaceRepositoryError::CorruptData)?;
        match version {
            SCHEMA_VERSION => {}
            5..=9 => {
                let object = value
                    .as_object_mut()
                    .ok_or(WorkspaceRepositoryError::CorruptData)?;
                if version == 5 {
                    object.insert("recentProfileIds".into(), Value::Array(Vec::new()));
                }
                object.insert("recentGitRepositories".into(), Value::Array(Vec::new()));
                object.insert("schemaVersion".into(), Value::from(SCHEMA_VERSION));
                if version < 7 {
                    add_terminal_restore_directories(&mut value);
                }
                if version < 9 {
                    migrate_git_targets(&mut value);
                }
            }
            _ => return Err(WorkspaceRepositoryError::UnsupportedSchemaVersion(version)),
        }
        let document = serde_json::from_value::<DocumentRecord>(value)
            .map_err(|_| WorkspaceRepositoryError::CorruptData)?
            .into_domain();
        document
            .validate()
            .map_err(|_| WorkspaceRepositoryError::CorruptData)?;
        Ok(Some(document))
    }

    fn save_unlocked(&self, document: &WorkspaceDocument) -> Result<(), WorkspaceRepositoryError> {
        document
            .validate()
            .map_err(|_| WorkspaceRepositoryError::CorruptData)?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|_| WorkspaceRepositoryError::Io)?;
        }
        let mut bytes = serde_json::to_vec_pretty(&DocumentRecord::from_domain(document))
            .map_err(|_| WorkspaceRepositoryError::Io)?;
        bytes.push(b'\n');
        let mut file =
            AtomicWriteFile::open(&self.path).map_err(|_| WorkspaceRepositoryError::Io)?;
        file.write_all(&bytes)
            .map_err(|_| WorkspaceRepositoryError::Io)?;
        file.commit().map_err(|_| WorkspaceRepositoryError::Io)
    }
}

impl WorkspaceRepository for JsonWorkspaceRepository {
    fn load(&self) -> Result<Option<WorkspaceDocument>, WorkspaceRepositoryError> {
        let _guard = self.lock()?;
        self.load_unlocked()
    }

    fn save(&self, document: &WorkspaceDocument) -> Result<(), WorkspaceRepositoryError> {
        let _guard = self.lock()?;
        // A file may have been replaced by a newer version since the last
        // successful load. Never overwrite a layout we cannot read.
        self.load_unlocked()?;
        self.save_unlocked(document)
    }
}

fn add_terminal_restore_directories(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("terminal") {
                object.insert("restoreDirectory".into(), Value::Null);
            }
            for nested in object.values_mut() {
                add_terminal_restore_directories(nested);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(add_terminal_restore_directories),
        _ => {}
    }
}

fn migrate_git_targets(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("git") {
                let repository_path = object.remove("repositoryPath").unwrap_or(Value::Null);
                let target = match repository_path {
                    Value::String(path) => serde_json::json!({ "type": "local", "path": path }),
                    _ => serde_json::json!({ "type": "unbound" }),
                };
                object.insert("target".into(), target);
            }
            for nested in object.values_mut() {
                migrate_git_targets(nested);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(migrate_git_targets),
        _ => {}
    }
}

fn contains_forbidden_field(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.iter().any(|(key, nested)| {
            let normalized: String = key
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .flat_map(char::to_lowercase)
                .collect();
            matches!(
                normalized.as_str(),
                "password"
                    | "passphrase"
                    | "privatekeydata"
                    | "sessionid"
                    | "terminaloutput"
                    | "terminalbuffer"
            ) || contains_forbidden_field(nested)
        }),
        Value::Array(values) => values.iter().any(contains_forbidden_field),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::JsonWorkspaceRepository;
    use crate::{
        domain::workspace::{LayoutNode, RecentGitRepository, Workspace, WorkspaceDocument},
        ports::workspace_repository::{WorkspaceRepository, WorkspaceRepositoryError},
    };

    fn document() -> WorkspaceDocument {
        WorkspaceDocument {
            active_workspace_id: "workspace-1".into(),
            recent_profile_ids: vec!["profile-1".into()],
            recent_git_repositories: vec![
                RecentGitRepository::Local {
                    path: "D:/work/project".into(),
                },
                RecentGitRepository::Remote {
                    profile_id: "profile-1".into(),
                    path: "/srv/project".into(),
                },
            ],
            workspaces: vec![Workspace {
                id: "workspace-1".into(),
                name: "Workspace".into(),
                active_block_id: "network-1".into(),
                layout: LayoutNode::Split {
                    id: "split-1".into(),
                    direction: crate::domain::workspace::SplitDirection::Horizontal,
                    ratio: 0.5,
                    first: Box::new(LayoutNode::Terminal {
                        block_id: "block-1".into(),
                        profile_id: Some("profile-1".into()),
                        restore_directory: Some("/srv/project".into()),
                    }),
                    second: Box::new(LayoutNode::Network {
                        block_id: "network-1".into(),
                        profile_id: Some("profile-1".into()),
                    }),
                },
            }],
        }
    }

    #[test]
    fn web_layout_round_trip_contains_only_connection_reference() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("web.json");
        let repository = JsonWorkspaceRepository::new(path.clone());
        let mut value = document();
        value.workspaces[0].active_block_id = "web-1".into();
        if let LayoutNode::Split { second, .. } = &mut value.workspaces[0].layout {
            **second = LayoutNode::Web {
                block_id: "web-1".into(),
                profile_id: Some("profile-1".into()),
            };
        }
        repository.save(&value).unwrap();
        assert_eq!(repository.load().unwrap(), Some(value));
        let json = fs::read_to_string(path).unwrap();
        for forbidden in ["sessionId", "url", "proxyPort", "cookie"] {
            assert!(!json.contains(forbidden));
        }
    }

    #[test]
    fn round_trips_v10_git_history_without_runtime_or_secret_fields() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let repository = JsonWorkspaceRepository::new(path.clone());
        repository.save(&document()).expect("save workspace");

        assert_eq!(repository.load().expect("load workspace"), Some(document()));
        let json = fs::read_to_string(path).expect("workspace json");
        assert!(json.contains("\"schemaVersion\": 10"));
        assert!(json.contains("\"recentProfileIds\""));
        assert!(json.contains("\"recentGitRepositories\""));
        assert!(json.contains("\"path\": \"D:/work/project\""));
        assert!(json.contains("\"path\": \"/srv/project\""));
        assert!(json.contains("\"type\": \"network\""));
        assert!(json.contains("\"blockId\": \"block-1\""));
        assert!(json.contains("\"profileId\": \"profile-1\""));
        assert!(json.contains("\"restoreDirectory\": \"/srv/project\""));
        assert!(!json.contains("sourceBlockId"));
        assert!(!json.contains("block_id"));
        for forbidden in ["password", "passphrase", "sessionId", "terminalOutput"] {
            assert!(!json.contains(forbidden));
        }
    }

    #[test]
    fn migrates_v5_v6_and_v7_workspace_schemas_without_overwriting_until_save() {
        for version in [5, 6, 7] {
            let directory = tempdir().expect("temporary directory");
            let path = directory.path().join("workspaces.json");
            let mut value = serde_json::to_value(super::DocumentRecord::from_domain(&document()))
                .expect("workspace fixture");
            value["schemaVersion"] = serde_json::json!(version);
            value
                .as_object_mut()
                .expect("object")
                .remove("recentGitRepositories");
            if version < 7 {
                value["workspaces"][0]["layout"]["first"]
                    .as_object_mut()
                    .expect("terminal record")
                    .remove("restoreDirectory");
            }
            if version == 5 {
                value
                    .as_object_mut()
                    .expect("object")
                    .remove("recentProfileIds");
            }
            let fixture = serde_json::to_vec_pretty(&value).expect("serialize fixture");
            fs::write(&path, &fixture).expect("legacy fixture");
            let repository = JsonWorkspaceRepository::new(path.clone());

            let mut expected = document();
            expected.recent_git_repositories.clear();
            if version < 7
                && let LayoutNode::Split { first, .. } = &mut expected.workspaces[0].layout
                && let LayoutNode::Terminal {
                    restore_directory, ..
                } = first.as_mut()
            {
                *restore_directory = None;
            }
            if version == 5 {
                expected.recent_profile_ids.clear();
            }
            assert_eq!(repository.load(), Ok(Some(expected)));
            assert_eq!(fs::read(path).expect("preserved"), fixture);
        }
    }

    #[test]
    fn migrates_v9_to_empty_git_history_without_overwriting_until_save() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let mut value = serde_json::to_value(super::DocumentRecord::from_domain(&document()))
            .expect("workspace fixture");
        value["schemaVersion"] = serde_json::json!(9);
        value
            .as_object_mut()
            .expect("object")
            .remove("recentGitRepositories");
        let fixture = serde_json::to_vec_pretty(&value).expect("serialize fixture");
        fs::write(&path, &fixture).expect("legacy fixture");
        let repository = JsonWorkspaceRepository::new(path.clone());

        let mut expected = document();
        expected.recent_git_repositories.clear();
        assert_eq!(repository.load(), Ok(Some(expected.clone())));
        assert_eq!(fs::read(&path).expect("preserved"), fixture);

        repository.save(&expected).expect("save v10");
        let saved = fs::read_to_string(path).expect("saved");
        assert!(saved.contains("\"schemaVersion\": 10"));
        assert!(saved.contains("\"recentGitRepositories\": []"));
    }

    #[test]
    fn round_trips_a_git_leaf_with_a_local_target() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let repository = JsonWorkspaceRepository::new(path.clone());
        let mut document = document();
        if let LayoutNode::Split { second, .. } = &mut document.workspaces[0].layout {
            **second = LayoutNode::Git {
                block_id: "git-1".into(),
                target: crate::domain::workspace::GitTarget::Local {
                    path: "D:/work/project".into(),
                },
            };
        }
        document.workspaces[0].active_block_id = "git-1".into();

        repository.save(&document).expect("save git workspace");

        assert_eq!(repository.load(), Ok(Some(document)));
        let json = fs::read_to_string(path).expect("workspace json");
        assert!(json.contains("\"type\": \"git\""));
        assert!(json.contains("\"type\": \"local\""));
        assert!(json.contains("\"path\": \"D:/work/project\""));
    }

    #[test]
    fn round_trips_a_remote_git_target_without_runtime_or_command_payloads() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let repository = JsonWorkspaceRepository::new(path.clone());
        let mut document = document();
        if let LayoutNode::Split { second, .. } = &mut document.workspaces[0].layout {
            **second = LayoutNode::Git {
                block_id: "git-remote".into(),
                target: crate::domain::workspace::GitTarget::Remote {
                    profile_id: "profile-1".into(),
                    path: "/srv/project".into(),
                },
            };
        }
        document.workspaces[0].active_block_id = "git-remote".into();
        repository
            .save(&document)
            .expect("save remote Git workspace");
        assert_eq!(repository.load(), Ok(Some(document)));
        let json = fs::read_to_string(path).expect("workspace json");
        assert!(json.contains("\"type\": \"remote\""));
        assert!(json.contains("\"profileId\": \"profile-1\""));
        assert!(json.contains("\"path\": \"/srv/project\""));
        for forbidden in [
            "sessionId",
            "snapshot",
            "stdin",
            "command",
            "password",
            "privateKeyData",
        ] {
            assert!(!json.contains(forbidden), "persisted {forbidden}");
        }
    }

    #[test]
    fn migrates_v8_git_repository_path_to_v10_target_without_overwriting_until_save() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let fixture = br#"{
  "schemaVersion": 8,
  "activeWorkspaceId": "workspace-1",
  "recentProfileIds": [],
  "workspaces": [{
    "id": "workspace-1",
    "name": "Workspace",
    "activeBlockId": "terminal-1",
    "layout": {
      "type": "split", "id": "split-1", "direction": "horizontal", "ratio": 0.5,
      "first": { "type": "terminal", "blockId": "terminal-1", "profileId": null, "restoreDirectory": null },
      "second": { "type": "git", "blockId": "git-1", "repositoryPath": "D:/work/project" }
    }
  }]
}"#;
        fs::write(&path, fixture).expect("v8 fixture");
        let repository = JsonWorkspaceRepository::new(path.clone());
        let document = repository.load().expect("load migrated").expect("document");
        let LayoutNode::Split { second, .. } = &document.workspaces[0].layout else {
            panic!("split")
        };
        assert_eq!(
            second.as_ref(),
            &LayoutNode::Git {
                block_id: "git-1".into(),
                target: crate::domain::workspace::GitTarget::Local {
                    path: "D:/work/project".into()
                },
            }
        );
        assert_eq!(fs::read(&path).expect("preserved"), fixture);
        repository.save(&document).expect("save v9");
        let saved = fs::read_to_string(path).expect("saved");
        assert!(saved.contains("\"schemaVersion\": 10"));
        assert!(saved.contains("\"recentGitRepositories\": []"));
        assert!(!saved.contains("repositoryPath"));
    }

    #[test]
    fn rejects_older_workspace_schemas_without_overwriting_source() {
        for version in [1, 2, 3, 4] {
            let directory = tempdir().expect("temporary directory");
            let path = directory.path().join("workspaces.json");
            let fixture = format!(
                r#"{{"schemaVersion":{version},"activeWorkspaceId":"workspace-1","workspaces":[]}}"#
            );
            fs::write(&path, fixture.as_bytes()).expect("legacy fixture");
            let repository = JsonWorkspaceRepository::new(path.clone());
            assert_eq!(
                repository.load(),
                Err(WorkspaceRepositoryError::UnsupportedSchemaVersion(version))
            );
            assert_eq!(fs::read(path).expect("preserved"), fixture.as_bytes());
        }
    }

    #[test]
    fn rejects_sensitive_and_unknown_documents_without_overwriting() {
        let directory = tempdir().expect("temporary directory");
        let path = directory.path().join("workspaces.json");
        let sensitive = br#"{"schemaVersion":3,"password":"forbidden","activeWorkspaceId":"x","workspaces":[]}"#;
        fs::write(&path, sensitive).expect("fixture");
        let repository = JsonWorkspaceRepository::new(path.clone());
        assert_eq!(
            repository.load(),
            Err(WorkspaceRepositoryError::SensitiveField)
        );
        assert_eq!(
            repository.save(&document()),
            Err(WorkspaceRepositoryError::SensitiveField)
        );
        assert_eq!(fs::read(&path).expect("preserved"), sensitive);

        fs::write(
            &path,
            br#"{"schemaVersion":99,"activeWorkspaceId":"x","workspaces":[]}"#,
        )
        .expect("unknown fixture");
        assert_eq!(
            repository.load(),
            Err(WorkspaceRepositoryError::UnsupportedSchemaVersion(99))
        );
        let original = fs::read(&path).unwrap();
        assert_eq!(
            repository.save(&document()),
            Err(WorkspaceRepositoryError::UnsupportedSchemaVersion(99))
        );
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::write(&path, b"{").unwrap();
        assert_eq!(
            repository.save(&document()),
            Err(WorkspaceRepositoryError::CorruptData)
        );
        assert_eq!(fs::read(&path).unwrap(), b"{");
    }
}
