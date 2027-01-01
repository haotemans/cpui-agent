use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex, Weak};

use crate::types::{
    FileChangeKind, FileDiffStat, MergeResult, RepoInfo, WorkspaceDiff, WorkspaceError,
    WorktreeHandle,
};

pub trait WorkspaceService: Send + Sync {
    fn inspect_repo(&self, repo_path: &Path) -> Result<RepoInfo, WorkspaceError>;
    fn create_worktree(
        &self,
        repo_path: &Path,
        worktrees_root: &Path,
        task_id: &str,
        base_branch: &str,
    ) -> Result<WorktreeHandle, WorkspaceError>;
    fn inspect_diff(&self, handle: &WorktreeHandle) -> Result<WorkspaceDiff, WorkspaceError>;
    fn commit_and_merge(
        &self,
        handle: &WorktreeHandle,
        commit_message: &str,
    ) -> Result<MergeResult, WorkspaceError>;
    fn discard_worktree(&self, handle: &WorktreeHandle) -> Result<(), WorkspaceError>;
}

#[derive(Debug, Default, Clone)]
pub struct GitWorkspaceManager;

impl GitWorkspaceManager {
    pub fn new() -> Self {
        Self
    }
}

// A second worktree add or prune can read a half-created commondir file.
// All linked checkouts share the same registry. Keep its mutations exclusive
// without blocking agents, checks, or setup in an unrelated repository.
fn worktree_lock(repo: &Path) -> Result<Arc<Mutex<()>>, WorkspaceError> {
    type Locks = HashMap<PathBuf, Weak<Mutex<()>>>;
    static LOCKS: LazyLock<Mutex<Locks>> = LazyLock::new(Mutex::default);

    let common = run_git(repo, &["rev-parse", "--git-common-dir"])?;
    let key = repo
        .join(common.trim_end_matches(['\r', '\n']))
        .canonicalize()?;
    let mut locks = LOCKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
        return Ok(lock);
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(key, Arc::downgrade(&lock));
    Ok(lock)
}

impl WorkspaceService for GitWorkspaceManager {
    fn inspect_repo(&self, repo_path: &Path) -> Result<RepoInfo, WorkspaceError> {
        if !repo_path.exists() {
            return Err(WorkspaceError::InvalidRepository(
                repo_path.display().to_string(),
            ));
        }

        let root_raw = run_git(repo_path, &["rev-parse", "--show-toplevel"])
            .map_err(|_| WorkspaceError::InvalidRepository(repo_path.display().to_string()))?;
        let root_path = PathBuf::from(root_raw.trim());

        let current_branch = run_git(&root_path, &["symbolic-ref", "--short", "HEAD"])
            .or_else(|_| run_git(&root_path, &["rev-parse", "--short", "HEAD"]))?
            .trim()
            .to_string();

        let head_commit = run_git(&root_path, &["rev-parse", "HEAD"])?
            .trim()
            .to_string();

        let status = run_git(&root_path, &["status", "--porcelain"])?;
        let is_clean = status.trim().is_empty();

        Ok(RepoInfo {
            root_path,
            current_branch,
            head_commit,
            is_clean,
        })
    }

    fn create_worktree(
        &self,
        repo_path: &Path,
        worktrees_root: &Path,
        task_id: &str,
        base_branch: &str,
    ) -> Result<WorktreeHandle, WorkspaceError> {
        fs::create_dir_all(worktrees_root)?;
        let repo = self.inspect_repo(repo_path)?;
        let worktree_path = worktrees_root.join(task_id);
        let branch_name = format!("cpui-agent/{task_id}");

        let lock = worktree_lock(&repo.root_path)?;
        let _guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let base_commit = run_git(&repo.root_path, &["rev-parse", base_branch])?
            .trim()
            .to_string();

        if worktree_path.exists() {
            let _ = fs::remove_dir_all(&worktree_path);
        }
        let _ = run_git(&repo.root_path, &["worktree", "prune"]);

        let wt_str = worktree_path.to_string_lossy().into_owned();
        run_git(
            &repo.root_path,
            &["worktree", "add", "-b", &branch_name, &wt_str, base_branch],
        )?;

        Ok(WorktreeHandle {
            repo_path: repo.root_path,
            worktree_path,
            branch_name,
            base_branch: base_branch.to_string(),
            base_commit,
        })
    }

    fn inspect_diff(&self, handle: &WorktreeHandle) -> Result<WorkspaceDiff, WorkspaceError> {
        if !handle.worktree_path.exists() {
            return Ok(WorkspaceDiff::default());
        }

        // Intent-to-add lets newly created files appear in `git diff`.
        {
            // Git for Windows can fail when two worktrees create the shared empty
            // blob at once. Serialize only the index update, leaving diffs parallel.
            #[cfg(windows)]
            static INTENT_TO_ADD: std::sync::Mutex<()> = std::sync::Mutex::new(());
            #[cfg(windows)]
            let _guard = INTENT_TO_ADD
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            run_git(&handle.worktree_path, &["add", "-N", "."])?;
        }

        let name_status = run_git(
            &handle.worktree_path,
            &["diff", "--name-status", &handle.base_commit],
        )?;
        let numstat = run_git(
            &handle.worktree_path,
            &["diff", "--numstat", &handle.base_commit],
        )?;
        let unified_diff = run_git(&handle.worktree_path, &["diff", &handle.base_commit])?;

        let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
        for line in numstat.lines() {
            let mut parts = line.split('\t');
            let Some(add_s) = parts.next() else { continue };
            let Some(del_s) = parts.next() else { continue };
            let Some(path) = parts.next() else { continue };
            let adds = add_s.parse::<usize>().unwrap_or(0);
            let dels = del_s.parse::<usize>().unwrap_or(0);
            counts.insert(path.to_string(), (adds, dels));
        }

        let mut files = Vec::new();
        let mut total_additions = 0usize;
        let mut total_deletions = 0usize;

        for line in name_status.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                continue;
            }
            let status_code = parts[0];
            let (kind, path) = if status_code.starts_with('R') && parts.len() >= 3 {
                (FileChangeKind::Renamed, parts[2].to_string())
            } else {
                let kind = match status_code.chars().next().unwrap_or('M') {
                    'A' => FileChangeKind::Added,
                    'D' => FileChangeKind::Deleted,
                    'R' => FileChangeKind::Renamed,
                    _ => FileChangeKind::Modified,
                };
                (kind, parts[1].to_string())
            };

            let (additions, deletions) = counts.get(&path).copied().unwrap_or((0, 0));
            total_additions += additions;
            total_deletions += deletions;
            files.push(FileDiffStat {
                path,
                kind,
                additions,
                deletions,
            });
        }

        Ok(WorkspaceDiff {
            files,
            total_additions,
            total_deletions,
            unified_diff,
        })
    }

    fn commit_and_merge(
        &self,
        handle: &WorktreeHandle,
        commit_message: &str,
    ) -> Result<MergeResult, WorkspaceError> {
        let lock = worktree_lock(&handle.repo_path)?;
        let _guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let main_status = run_git(&handle.repo_path, &["status", "--porcelain"])?;
        if !main_status.trim().is_empty() {
            return Err(WorkspaceError::MainRepoDirty);
        }

        let wt_status = run_git(&handle.worktree_path, &["status", "--porcelain"])?;
        if !wt_status.trim().is_empty() {
            run_git(&handle.worktree_path, &["add", "-A"])?;
            run_git_commit(&handle.worktree_path, &["commit", "-m", commit_message])?;
        }

        let task_commit = run_git(&handle.worktree_path, &["rev-parse", "HEAD"])?
            .trim()
            .to_string();

        let current_branch = run_git(&handle.repo_path, &["symbolic-ref", "--short", "HEAD"])
            .unwrap_or_default()
            .trim()
            .to_string();
        if current_branch != handle.base_branch {
            run_git(&handle.repo_path, &["checkout", &handle.base_branch])?;
        }

        let merge_msg = format!("Merge {}: {}", handle.branch_name, commit_message);
        run_git_commit(
            &handle.repo_path,
            &["merge", "--no-ff", &handle.branch_name, "-m", &merge_msg],
        )?;
        let merge_commit = run_git(&handle.repo_path, &["rev-parse", "HEAD"])?
            .trim()
            .to_string();

        let wt_str = handle.worktree_path.to_string_lossy().into_owned();
        let _ = run_git(
            &handle.repo_path,
            &["worktree", "remove", "--force", &wt_str],
        );
        let _ = run_git(&handle.repo_path, &["worktree", "prune"]);
        let _ = run_git(&handle.repo_path, &["branch", "-d", &handle.branch_name]);

        Ok(MergeResult {
            task_commit,
            merge_commit,
            merged_into_branch: handle.base_branch.clone(),
        })
    }

    fn discard_worktree(&self, handle: &WorktreeHandle) -> Result<(), WorkspaceError> {
        let lock = worktree_lock(&handle.repo_path)?;
        let _guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let wt_str = handle.worktree_path.to_string_lossy().into_owned();
        if handle.worktree_path.exists() {
            let _ = run_git(
                &handle.repo_path,
                &["worktree", "remove", "--force", &wt_str],
            );
            if handle.worktree_path.exists() {
                let _ = fs::remove_dir_all(&handle.worktree_path);
            }
        }
        let _ = run_git(&handle.repo_path, &["worktree", "prune"]);
        let _ = run_git(&handle.repo_path, &["branch", "-D", &handle.branch_name]);
        Ok(())
    }
}

pub(crate) fn run_git(cwd: &Path, args: &[&str]) -> Result<String, WorkspaceError> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(WorkspaceError::GitFailed {
            command: format!("git {}", args.join(" ")),
            stderr: if stderr.is_empty() { stdout } else { stderr },
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn run_git_commit(cwd: &Path, args: &[&str]) -> Result<String, WorkspaceError> {
    let mut full_args = vec![
        "-c",
        "user.name=CPUI Agent",
        "-c",
        "user.email=cpui-agent@local",
    ];
    full_args.extend_from_slice(args);
    run_git(cwd, &full_args)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use tempfile::tempdir;

    use super::*;
    use crate::demo::DemoRepoFixture;

    #[test]
    fn parallel_worktrees_isolate_edits_and_inspect_diff_detects_added_and_modified() {
        let tmp = tempdir().unwrap();
        let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
        let mgr = GitWorkspaceManager::new();
        let wt_root = tmp.path().join("worktrees");

        let start = std::sync::Barrier::new(2);
        let create = |id: &str| {
            start.wait();
            mgr.create_worktree(&demo.repo_path, &wt_root, id, "main")
                .unwrap()
        };
        let (wt1, wt2) = std::thread::scope(|scope| {
            let first = scope.spawn(|| create("task-001"));
            let second = create("task-002");
            (first.join().unwrap(), second)
        });

        fs::write(wt1.worktree_path.join("notes.txt"), "hello from wt1\n").unwrap();
        fs::write(wt1.worktree_path.join("README.md"), "# Updated by wt1\n").unwrap();
        fs::write(wt2.worktree_path.join("notes.txt"), "hello from wt2\n").unwrap();

        let start = std::sync::Barrier::new(2);
        let (diff1, diff2) = std::thread::scope(|scope| {
            let first = scope.spawn(|| {
                start.wait();
                mgr.inspect_diff(&wt1).unwrap()
            });
            start.wait();
            let second = mgr.inspect_diff(&wt2).unwrap();
            (first.join().unwrap(), second)
        });
        assert_eq!(diff1.files.len(), 2);
        assert!(
            diff1.files.iter().any(|f| f.path == "notes.txt"
                && f.kind == FileChangeKind::Added
                && f.additions == 1)
        );
        assert!(
            diff1
                .files
                .iter()
                .any(|f| f.path == "README.md" && f.kind == FileChangeKind::Modified)
        );
        assert!(diff1.unified_diff.contains("hello from wt1"));
        assert!(!diff1.unified_diff.contains("hello from wt2"));

        assert!(diff2.unified_diff.contains("hello from wt2"));
        assert!(!diff2.unified_diff.contains("hello from wt1"));

        // Main repo remains clean.
        assert!(mgr.inspect_repo(&demo.repo_path).unwrap().is_clean);
    }

    #[test]
    fn worktree_lock_is_shared_by_linked_checkouts_but_not_unrelated_repositories() {
        let tmp = tempdir().unwrap();
        let repo = DemoRepoFixture::create_or_reset(&tmp.path().join("repo")).unwrap();
        let other = DemoRepoFixture::create_or_reset(&tmp.path().join("other")).unwrap();
        let linked = GitWorkspaceManager::new()
            .create_worktree(
                &repo.repo_path,
                &tmp.path().join("worktrees"),
                "linked",
                "main",
            )
            .unwrap();

        let root = worktree_lock(&repo.repo_path).unwrap();
        let _guard = root.lock().unwrap();
        let same = worktree_lock(&linked.worktree_path).unwrap();
        assert!(matches!(
            same.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ));
        let independent = worktree_lock(&other.repo_path).unwrap();
        assert!(independent.try_lock().is_ok());
    }

    #[test]
    fn commit_and_merge_and_discard_worktree() {
        let tmp = tempdir().unwrap();
        let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
        let mgr = GitWorkspaceManager::new();
        let wt_root = tmp.path().join("worktrees");

        let wt1 = mgr
            .create_worktree(&demo.repo_path, &wt_root, "task-merge", "main")
            .unwrap();
        fs::write(wt1.worktree_path.join("extra.txt"), "merged line\n").unwrap();

        let merged = mgr.commit_and_merge(&wt1, "Add extra.txt").unwrap();
        assert_eq!(merged.merged_into_branch, "main");
        assert!(!wt1.worktree_path.exists());
        // Git may check out the merged text as CRLF when core.autocrlf is enabled.
        let merged_text = fs::read_to_string(demo.repo_path.join("extra.txt")).unwrap();
        assert_eq!(merged_text.replace("\r\n", "\n"), "merged line\n");

        let wt2 = mgr
            .create_worktree(&demo.repo_path, &wt_root, "task-discard", "main")
            .unwrap();
        fs::write(wt2.worktree_path.join("discard.txt"), "nope\n").unwrap();
        mgr.discard_worktree(&wt2).unwrap();
        assert!(!wt2.worktree_path.exists());
        assert!(!demo.repo_path.join("discard.txt").exists());
    }

    #[test]
    fn commit_and_merge_rejects_dirty_main_repo() {
        let tmp = tempdir().unwrap();
        let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
        let mgr = GitWorkspaceManager::new();
        let wt_root = tmp.path().join("worktrees");

        let wt = mgr
            .create_worktree(&demo.repo_path, &wt_root, "task-dirty", "main")
            .unwrap();
        fs::write(wt.worktree_path.join("wt.txt"), "worktree change\n").unwrap();
        fs::write(demo.repo_path.join("dirty.txt"), "dirty main\n").unwrap();

        let err = mgr.commit_and_merge(&wt, "Should fail").unwrap_err();
        assert!(matches!(err, WorkspaceError::MainRepoDirty));
    }

    #[test]
    fn demo_repo_baseline_tests_pass() {
        let tmp = tempdir().unwrap();
        let demo = DemoRepoFixture::create_or_reset(&tmp.path().join("demo")).unwrap();
        let output = Command::new(crate::demo::PYTHON_BIN)
            .args([
                "-m",
                "unittest",
                "discover",
                "-s",
                ".",
                "-p",
                "test_*.py",
                "-v",
            ])
            .current_dir(&demo.repo_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
