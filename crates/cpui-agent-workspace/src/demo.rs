use std::fs;
use std::path::{Path, PathBuf};

use crate::git::{run_git, run_git_commit};
use crate::types::WorkspaceError;

const DEMO_README: &str = r#"# mini-pricing

Tiny demo repository created by CPUI Agent to demonstrate:

1. Isolated Git worktree creation per task.
2. Worker implementation followed by real `unittest` checks.
3. Reviewer inspection, targeted repair on failure, and re-verification.
4. Human approval before merging into `main`.
"#;

const DEMO_GITIGNORE: &str = "__pycache__/\n*.pyc\n";

const DEMO_PRICING: &str = r#"def apply_discount(price_cents: int, percent: int, max_discount_cents: int | None = None) -> int:
    if price_cents < 0:
        raise ValueError("price_cents must be non-negative")
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    discount = (price_cents * percent) // 100
    return price_cents - discount


def split_total(total_cents: int, parts: int) -> list[int]:
    base, remainder = divmod(total_cents, parts)
    return [base + (1 if i < remainder else 0) for i in range(parts)]
"#;

const DEMO_TESTS: &str = r#"import unittest

from pricing import apply_discount, split_total


class PricingTests(unittest.TestCase):
    def test_apply_discount_basic(self):
        self.assertEqual(apply_discount(1000, 15), 850)
        self.assertEqual(apply_discount(1000, 0), 1000)

    def test_split_total_even_and_remainder(self):
        self.assertEqual(split_total(100, 4), [25, 25, 25, 25])
        self.assertEqual(split_total(100, 3), [34, 33, 33])


if __name__ == "__main__":
    unittest.main()
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoRepoInfo {
    pub repo_path: PathBuf,
    pub default_check_command: String,
    pub default_task_title: String,
    pub default_task_prompt: String,
}

pub const PYTHON_BIN: &str = if cfg!(windows) { "python" } else { "python3" };

pub fn default_demo_check_command() -> String {
    format!("{PYTHON_BIN} -m unittest discover -s . -p \"test_*.py\" -v")
}

pub struct DemoRepoFixture;

impl DemoRepoFixture {
    pub fn create_or_reset(target_dir: &Path) -> Result<DemoRepoInfo, WorkspaceError> {
        if target_dir.exists() {
            fs::remove_dir_all(target_dir)?;
        }
        fs::create_dir_all(target_dir)?;

        run_git(target_dir, &["init", "-b", "main"])?;
        fs::write(target_dir.join(".gitignore"), DEMO_GITIGNORE)?;
        fs::write(target_dir.join("README.md"), DEMO_README)?;
        fs::write(target_dir.join("pricing.py"), DEMO_PRICING)?;
        fs::write(target_dir.join("test_pricing.py"), DEMO_TESTS)?;

        run_git(target_dir, &["add", "-A"])?;
        run_git_commit(
            target_dir,
            &["commit", "-m", "Initial commit: mini-pricing baseline"],
        )?;

        Ok(DemoRepoInfo {
            repo_path: target_dir.to_path_buf(),
            default_check_command: default_demo_check_command(),
            default_task_title: "Add discount cap and safe split_total validation".to_string(),
            default_task_prompt: "Enforce max_discount_cents cap in apply_discount and raise ValueError when parts <= 0 in split_total, with unit tests.".to_string(),
        })
    }
}
