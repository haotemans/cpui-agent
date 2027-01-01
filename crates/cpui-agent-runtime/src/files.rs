//! Yi's local file tools. All paths are relative to a single external worktree.
//! File contents are untrusted model input. No operation invokes a shell.
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::ExecutionControl;

const FILE_LIMIT: usize = 512 * 1024;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    List {
        #[serde(default)]
        path: String,
    },
    Read {
        path: String,
        #[serde(default)]
        start_line: usize,
    },
    Search {
        query: String,
        #[serde(default)]
        path: String,
    },
    Create {
        path: String,
        content: String,
    },
    Replace {
        path: String,
        old: String,
        new: String,
    },
    Done {
        message: String,
    },
}

impl Action {
    pub fn detail(&self) -> (&'static str, &str) {
        match self {
            Self::List { path } => ("list", path),
            Self::Read { path, .. } => ("read", path),
            Self::Search { path, .. } => ("search", path),
            Self::Create { path, .. } => ("create", path),
            Self::Replace { path, .. } => ("replace", path),
            Self::Done { .. } => ("done", ""),
        }
    }
}

pub(crate) fn clip(value: &str, limit: usize) -> String {
    if value.len() <= limit {
        return value.to_owned();
    }
    let mut end = limit;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n…", &value[..end])
}

pub(crate) fn protected(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "" | "."
            | ".."
            | ".git"
            | ".ssh"
            | ".aws"
            | ".gnupg"
            | ".npmrc"
            | ".netrc"
            | ".pypirc"
            | "id_rsa"
            | "id_ed25519"
            | "credentials"
            | "credentials.json"
            | "auth.json"
            | "node_modules"
            | "target"
            | "__pycache__"
            | ".venv"
            | "con"
            | "aux"
            | "nul"
            | "prn"
    ) || name.starts_with(".env")
        || name.starts_with(".git~")
        || name.ends_with([' ', '.'])
        || name.contains([':', '\\', '/'])
        || name.chars().any(char::is_control)
        || [".pem", ".key", ".p12", ".pfx", ".jks", ".kdbx"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

fn link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub(crate) struct Files {
    root: PathBuf,
    seen: HashMap<PathBuf, String>,
}

impl Files {
    pub fn new(root: &Path) -> Result<Self, std::io::Error> {
        let root = root.canonicalize()?;
        Ok(Self {
            root,
            seen: HashMap::new(),
        })
    }

    fn resolve(&self, input: &str, create: bool) -> Result<PathBuf, String> {
        if input == "." || input.is_empty() {
            return if create {
                Err("A file name is required".into())
            } else {
                Ok(self.root.clone())
            };
        }
        let input = input.strip_prefix("./").unwrap_or(input);
        if input.len() > 1024 || input.split('/').any(protected) {
            return Err("Use an allowed worktree-relative path with forward slashes".into());
        }
        let mut path = self.root.clone();
        let mut parts = input.split('/').peekable();
        while let Some(name) = parts.next() {
            path.push(name);
            let last = parts.peek().is_none();
            match fs::symlink_metadata(&path) {
                Ok(meta) => {
                    if link(&meta)
                        || !(meta.is_dir() || last && meta.is_file())
                        || !path.canonicalize().is_ok_and(|p| p.starts_with(&self.root))
                    {
                        return Err("Links and special files are unavailable".into());
                    }
                    if last && create {
                        return Err("File exists. Read it before replacing text".into());
                    }
                }
                Err(e) if create && e.kind() == std::io::ErrorKind::NotFound => {
                    if !last {
                        fs::create_dir(&path)
                            .map_err(|_| "Could not create directory".to_string())?;
                    }
                }
                _ => return Err("File or directory unavailable".into()),
            }
        }
        Ok(path)
    }

    fn entries(&self, dir: &Path) -> Result<Vec<(String, bool)>, String> {
        let mut out = Vec::new();
        let entries = fs::read_dir(dir).map_err(|_| "Cannot list directory".to_string())?;
        for entry in entries.take(2000).flatten() {
            let Ok(rel) = entry
                .path()
                .strip_prefix(&self.root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
            else {
                continue;
            };
            if rel.split('/').any(protected) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if link(&meta) || !meta.is_dir() && !meta.is_file() {
                continue;
            }
            out.push((rel, meta.is_dir()));
        }
        out.sort();
        Ok(out)
    }

    fn search(
        &self,
        path: &str,
        query: &str,
        control: &ExecutionControl,
    ) -> Result<String, String> {
        if query.trim().is_empty() || query.len() > 256 || query.contains('\n') {
            return Err("Search needs a short, literal, single-line query".into());
        }
        let mut dirs = vec![self.resolve(path, false)?];
        let mut found = Vec::new();
        let mut scanned = 0;
        let mut bytes = 0;
        while let Some(dir) = dirs.pop() {
            for (rel, is_dir) in self.entries(&dir)? {
                if control.is_cancelled() {
                    return Err("Cancelled".into());
                }
                scanned += 1;
                if scanned > 1200 || bytes > 8 * 1024 * 1024 || found.len() >= 50 {
                    found.push("Search limit reached. Narrow the path.".to_string());
                    return Ok(found.join("\n"));
                }
                let Ok(file) = self.resolve(&rel, false) else {
                    continue;
                };
                if is_dir {
                    if rel.matches('/').count() < 8 {
                        dirs.push(file);
                    }
                    continue;
                }
                let Ok(content) = load_file(&file) else {
                    continue;
                };
                bytes += content.len();
                for (index, line) in content.lines().enumerate() {
                    if line.contains(query) {
                        found.push(format!("{rel}:{}: {}", index + 1, clip(line, 240)));
                        if found.len() >= 50 {
                            break;
                        }
                    }
                }
            }
        }
        if found.is_empty() {
            Ok("No matches".into())
        } else {
            Ok(found.join("\n"))
        }
    }

    pub fn run(&mut self, action: &Action, control: &ExecutionControl) -> Result<String, String> {
        if control.is_cancelled() {
            return Err("Cancelled".into());
        }
        match action {
            Action::List { path } => {
                let entries = self.entries(&self.resolve(path, false)?)?;
                Ok(entries
                    .into_iter()
                    .map(|(s, d)| if d { format!("{s}/") } else { s })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            Action::Read { path, start_line } => {
                let file = self.resolve(path, false)?;
                let content = load_file(&file)?;
                let result = content
                    .split_inclusive('\n')
                    .skip(start_line.saturating_sub(1))
                    .take(300)
                    .collect::<String>();
                self.seen.insert(file, content);
                Ok(result)
            }
            Action::Search { path, query } => self.search(path, query, control),
            Action::Create { path, content } => {
                ensure_text(content)?;
                let file = self.resolve(path, true)?;
                save(&file, content, true, control)?;
                self.seen.insert(file, content.clone());
                Ok("Created".into())
            }
            Action::Replace { path, old, new } => {
                let file = self.resolve(path, false)?;
                let original = load_file(&file)?;
                if self.seen.get(&file) != Some(&original) {
                    return Err("Read the current file first. It may have changed.".into());
                }
                if old.is_empty() || original.matches(old.as_str()).count() != 1 {
                    return Err(
                        "The old text must match exactly once. Read the file for context.".into(),
                    );
                }
                let result = original.replacen(old.as_str(), new, 1);
                ensure_text(&result)?;
                save(&file, &result, false, control)?;
                self.seen.insert(file, result);
                Ok("Replaced one match".into())
            }
            Action::Done { .. } => Err("No file operation".into()),
        }
    }
}

fn ensure_text(s: &str) -> Result<(), String> {
    if s.len() > FILE_LIMIT || s.contains('\0') {
        Err("Only small UTF-8 text files are supported".into())
    } else {
        Ok(())
    }
}

fn load_file(file: &Path) -> Result<String, String> {
    if !file.is_file() {
        return Err("Expected a regular file".into());
    }
    let mut text = String::new();
    fs::File::open(file)
        .and_then(|f| f.take(FILE_LIMIT as u64 + 1).read_to_string(&mut text))
        .map_err(|_| "Unable to read UTF-8 text".to_string())?;
    ensure_text(&text)?;
    Ok(text)
}

fn save(
    file: &Path,
    contents: &str,
    create: bool,
    control: &ExecutionControl,
) -> Result<(), String> {
    let result = (|| -> std::io::Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(file.parent().expect("worktree file"))?;
        temp.write_all(contents.as_bytes())?;
        if !create {
            temp.as_file()
                .set_permissions(fs::metadata(file)?.permissions())?;
        }
        temp.as_file().sync_all()?;
        if control.is_cancelled() {
            return Err(std::io::Error::other("cancelled"));
        }
        if create {
            temp.persist_noclobber(file)?;
        } else {
            temp.persist(file)?;
        }
        Ok(())
    })();
    result.map_err(|_| "Unable to save the file in this worktree".to_string())
}
