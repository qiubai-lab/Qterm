//! Compiled only against the pre-migration qterm-core by test-gpui-migration.py.
use qterm_core::{
    application::workspace_service::WorkspaceService,
    domain::workspace::{
        GitTarget, LayoutNode as Node, RecentGitRepository, SplitDirection, Workspace,
        WorkspaceDocument,
    },
    infrastructure::persistence::json_workspace_repository::JsonWorkspaceRepository,
};
use std::path::PathBuf;

fn split(id: &str, first: Node, second: Node, ratio: f64) -> Node {
    Node::Split {
        id: id.into(),
        direction: SplitDirection::Horizontal,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    }
}

fn fixture(edited: bool) -> WorkspaceDocument {
    let shell = Node::Terminal {
        block_id: "shell".into(),
        profile_id: None,
        restore_directory: Some(if edited { "/work/edited" } else { "/work" }.into()),
    };
    let web = Node::Web {
        block_id: "removed".into(),
        profile_id: Some("old-host".into()),
    };
    let files = Node::Files {
        block_id: "files".into(),
        profile_id: Some("old-host".into()),
        path: "/data".into(),
    };
    let git = Node::Git {
        block_id: "git".into(),
        target: GitTarget::Remote {
            profile_id: "old-host".into(),
            path: "/repo".into(),
        },
    };
    let network = Node::Network {
        block_id: "net".into(),
        profile_id: Some("old-host".into()),
    };
    let tools = split("tools", git, split("side", network, web, 0.45), 0.5);
    let layout = split(
        "main",
        split("pair", shell, files, 0.6),
        tools,
        if edited { 0.65 } else { 0.5 },
    );
    WorkspaceDocument {
        active_workspace_id: "one".into(),
        recent_profile_ids: vec!["old-host".into()],
        recent_git_repositories: vec![
            RecentGitRepository::Local {
                path: "/work".into(),
            },
            RecentGitRepository::Remote {
                profile_id: "old-host".into(),
                path: "/repo".into(),
            },
        ],
        workspaces: vec![Workspace {
            id: "one".into(),
            name: if edited { "修改后" } else { "初始" }.into(),
            active_block_id: "shell".into(),
            layout,
        }],
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().unwrap());
    let mode = args.next().unwrap();
    let service = WorkspaceService::new(JsonWorkspaceRepository::new(
        root.join("device/workspaces.json"),
    ));
    if mode == "create" {
        assert_eq!(service.load().unwrap(), None);
        service.save(fixture(false)).unwrap();
    }
    assert_eq!(service.load().unwrap(), Some(fixture(mode == "edited")));
    println!("legacy {:?} passed", mode);
}
