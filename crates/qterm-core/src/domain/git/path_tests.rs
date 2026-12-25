use super::{RemoteGitAction, validate_local_paths, validate_posix_paths};
use std::path::Path;

#[test]
fn local_git_paths_follow_host_repository_relative_semantics() {
    // In a cross build the manifest directory uses the build machine's path syntax.
    let absolute = std::env::current_dir()
        .expect("working directory")
        .display()
        .to_string();
    assert!(Path::new(&absolute).is_absolute(), "{absolute}");
    assert!(validate_local_paths(&[absolute]).is_err());
    assert!(validate_local_paths(&["../outside.txt".into()]).is_err());
    assert!(validate_local_paths(&["dir/../outside.txt".into()]).is_err());
    assert!(
        validate_local_paths(&[
            "-leading.txt".into(),
            "dir/空 格.txt".into(),
            "[ab].txt".into(),
        ])
        .is_ok()
    );

    #[cfg(not(windows))]
    assert!(validate_local_paths(&["C:/absolute.txt".into()]).is_ok());

    #[cfg(windows)]
    for path in [
        "C:/absolute.txt",
        r"C:\absolute.txt",
        r"C:drive-relative.txt",
        r"\rooted.txt",
        r"\\server\share\file.txt",
    ] {
        assert!(validate_local_paths(&[path.into()]).is_err(), "{path}");
    }
}

#[test]
fn remote_git_paths_use_stable_posix_repository_relative_semantics() {
    assert!(
        validate_posix_paths(&[
            "C:/absolute.txt".into(),
            "-leading.txt".into(),
            "dir/空 格.txt".into(),
        ])
        .is_ok()
    );
    for path in ["/absolute.txt", "../outside.txt", "dir/../outside.txt"] {
        assert!(validate_posix_paths(&[path.into()]).is_err(), "{path}");
        assert!(
            RemoteGitAction::Stage {
                repository: "/srv/repo".into(),
                paths: vec![path.into()],
            }
            .validate()
            .is_err(),
            "{path}"
        );
    }
    assert!(
        RemoteGitAction::Stage {
            repository: "/srv/repo".into(),
            paths: vec!["C:/absolute.txt".into()],
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn git_path_lists_preserve_bounded_payload_rules() {
    for validate in [
        validate_local_paths as fn(&[String]) -> Result<(), super::GitError>,
        validate_posix_paths,
    ] {
        assert!(validate(&[]).is_err());
        assert!(validate(&["bad\0path".into()]).is_err());
        assert!(validate(&["x".repeat(super::MAX_GIT_PATH_BYTES + 1)]).is_err());
        assert!(validate(&vec!["path".into(); 10_001]).is_err());
    }
}
