pub mod demo;
pub mod git;
pub mod types;

pub use demo::{DemoRepoFixture, DemoRepoInfo};
pub use git::{GitWorkspaceManager, WorkspaceService};
pub use types::{
    FileChangeKind, FileDiffStat, MergeResult, RepoInfo, WorkspaceDiff, WorkspaceError,
    WorktreeHandle,
};
