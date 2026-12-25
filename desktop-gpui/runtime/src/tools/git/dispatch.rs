use crate::Desktop;
use qterm_core::domain::git::{GitError, GitSnapshot};
use qterm_protocol::git::RemoteGitActionDto as Action;
pub fn method(action: &Action) -> &'static str {
    match action {
        Action::Snapshot { .. } => "snapshot",
        Action::Initialize { .. } => "initialize",
        Action::Stage { .. } => "stage",
        Action::StageAll { .. } => "stage_all",
        Action::Unstage { .. } => "unstage",
        Action::UnstageAll { .. } => "unstage_all",
        Action::Discard { .. } => "discard",
        Action::Commit { .. } => "commit",
        Action::CreateBranch { .. } => "create_branch",
        Action::CreateBranchFrom { .. } => "create_branch_from",
        Action::CreateBranchFromCommit { .. } => "create_branch_from_commit",
        Action::RenameBranch { .. } => "rename_branch",
        Action::DeleteBranch { .. } => "delete_branch",
        Action::SwitchBranch { .. } => "switch_branch",
        Action::Fetch { .. } => "fetch",
        Action::Pull { .. } => "pull",
        Action::Push { .. } => "push",
        Action::TrackRemoteBranch { .. } => "track_remote_branch",
        Action::MergeBranch { .. } => "merge_branch",
        Action::ContinueMerge { .. } => "continue_merge",
        Action::AbortMerge { .. } => "abort_merge",
        Action::InitializeSubmodule { .. } => "initialize_submodule",
        Action::CheckoutSubmodule { .. } => "checkout_submodule",
    }
}
pub fn run(h: &Desktop, action: Action) -> Result<GitSnapshot, GitError> {
    match action {
        Action::Snapshot { path } => h.git.snapshot(path),
        Action::Initialize { path } => h.git.initialize(path),
        Action::Stage { repository, paths } => h.git.stage(repository, paths),
        Action::StageAll { repository } => h.git.stage_all(repository),
        Action::Unstage { repository, paths } => h.git.unstage(repository, paths),
        Action::UnstageAll { repository } => h.git.unstage_all(repository),
        Action::Discard { repository, paths } => h.git.discard(repository, paths),
        Action::Commit {
            repository,
            message,
        } => h.git.commit(repository, message),
        Action::CreateBranch { repository, name } => h.git.create_branch(repository, name),
        Action::CreateBranchFrom {
            repository,
            name,
            source_ref,
        } => h.git.create_branch_from(repository, name, source_ref),
        Action::CreateBranchFromCommit {
            repository,
            name,
            oid,
        } => h.git.create_branch_from_commit(repository, name, oid),
        Action::RenameBranch {
            repository,
            ref_name,
            new_name,
        } => h.git.rename_branch(repository, ref_name, new_name),
        Action::DeleteBranch {
            repository,
            ref_name,
        } => h.git.delete_branch(repository, ref_name),
        Action::SwitchBranch { repository, name } => h.git.switch_branch(repository, name),
        Action::Fetch { repository } => h.git.fetch(repository),
        Action::Pull { repository } => h.git.pull(repository),
        Action::Push { repository, remote } => h.git.push(repository, remote),
        Action::TrackRemoteBranch {
            repository,
            ref_name,
        } => h.git.track_remote_branch(repository, ref_name),
        Action::MergeBranch {
            repository,
            source_ref,
        } => h.git.merge_branch(repository, source_ref),
        Action::ContinueMerge { repository } => h.git.continue_merge(repository),
        Action::AbortMerge { repository } => h.git.abort_merge(repository),
        Action::InitializeSubmodule { repository, path } => {
            h.git.initialize_submodule(repository, path)
        }
        Action::CheckoutSubmodule { repository, path } => {
            h.git.checkout_submodule(repository, path)
        }
    }
}
