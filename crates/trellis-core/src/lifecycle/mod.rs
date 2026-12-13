//! Native task lifecycle. Persist portable repository-relative references.
mod archive;
mod create;
mod session;
pub use create::Create;

use chrono::Local;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TASKS: &str = ".trellis/tasks";
const SESSIONS: &str = ".trellis/.runtime/sessions";

pub struct Store<'a> {
    root: &'a Path,
    config: Value,
}

fn object(path: &Path) -> Result<Value> {
    if path.is_symlink() {
        return Err("Refusing linked metadata".into());
    }
    let data: Value = serde_json::from_slice(&fs::read(path)?)?;
    if !data.is_object() {
        return Err(format!("Invalid object in {}", path.display()).into());
    }
    Ok(data)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing parent")?)?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}

// Keep exact before-images until the last fallible filesystem operation succeeds.
#[derive(Default)]
struct Changes(Vec<(PathBuf, Option<Vec<u8>>)>);
impl Changes {
    fn replace(&mut self, path: &Path, bytes: Option<&[u8]>) -> Result<()> {
        if path.is_symlink() {
            return Err("Refusing linked metadata".into());
        }
        let old = if path.try_exists()? {
            Some(fs::read(path)?)
        } else {
            None
        };
        if let Some(bytes) = bytes {
            write(path, bytes)?
        } else {
            fs::remove_file(path)?;
        }
        self.0.push((path.to_owned(), old));
        Ok(())
    }
    fn save(&mut self, path: &Path, data: &Value) -> Result<()> {
        let mut bytes = serde_json::to_vec_pretty(data)?;
        bytes.push(b'\n');
        self.replace(path, Some(&bytes))
    }
    fn commit(mut self) {
        self.0.clear();
    }
}
impl Drop for Changes {
    fn drop(&mut self) {
        for (path, old) in self.0.drain(..).rev() {
            let result = match old {
                Some(bytes) => write(&path, &bytes),
                None => fs::remove_file(&path).map_err(Into::into),
            };
            if let Err(e) = result {
                eprintln!("Rollback failed for {}: {e}", path.display());
            }
        }
    }
}

fn component(s: &str) -> Result<()> {
    if s.is_empty()
        || s == "."
        || s == ".."
        || s.contains(['/', '\\', ':', '\0'])
        || s.ends_with(['.', ' '])
    {
        return Err(format!("Invalid task name: {s}").into());
    }
    Ok(())
}

impl<'a> Store<'a> {
    pub fn open(root: &'a Path) -> Result<Self> {
        let config_path = root.join(".trellis/config.yaml");
        let config = if config_path.try_exists()? {
            serde_yaml_ng::from_slice(&fs::read(config_path)?)?
        } else {
            Value::Null
        };
        let store = Self { root, config };
        for p in [
            TASKS,
            ".trellis/.runtime",
            SESSIONS,
            ".trellis/tasks/archive",
        ] {
            if root.join(p).is_symlink() {
                return Err(format!("Refusing linked directory: {p}").into());
            }
        }
        Ok(store)
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        let out = Command::new("git")
            .current_dir(self.root)
            .arg("--literal-pathspecs")
            .args(args)
            .output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string().into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }
    fn branch(&self) -> Option<String> {
        self.git(&["branch", "--show-current"])
            .ok()
            .filter(|s| !s.is_empty())
    }

    fn resolve(&self, input: &str) -> Result<String> {
        let base = self.root.join(TASKS);
        let input = input.replace('\\', "/");
        let path = Path::new(&input);
        let name = if path.is_absolute() {
            path.strip_prefix(&base)?.to_str().ok_or("Invalid path")?
        } else {
            input.strip_prefix(".trellis/tasks/").unwrap_or(&input)
        };
        component(name)?;
        let mut found = vec![];
        for entry in fs::read_dir(&base)? {
            let entry = entry?;
            let s = entry.file_name().to_string_lossy().into_owned();
            if s == "archive"
                || !entry.file_type()?.is_dir()
                || !entry.path().join("task.json").is_file()
            {
                continue;
            }
            if s == name {
                return Ok(s);
            }
            if s.get(5..6) == Some("-") && s.get(6..) == Some(name) {
                found.push(s);
            }
        }
        if found.len() != 1 {
            return Err(format!("Task not found or ambiguous: {input}").into());
        }
        Ok(found.remove(0))
    }

    fn record(&self, name: &str) -> PathBuf {
        self.root.join(TASKS).join(name).join("task.json")
    }

    // Reuse Trellis's existing bounded process-tree runner only for configured hooks.
    fn hook(&self, event: &str, path: &Path) {
        if self.config["hooks"][event]
            .as_array()
            .is_none_or(|a| a.is_empty())
        {
            return;
        }
        let script="import sys; from pathlib import Path; sys.path.insert(0,'.trellis/scripts'); from common.task_utils import run_task_hooks; run_task_hooks(sys.argv[1],Path(sys.argv[2]),Path.cwd())";
        let status = Command::new(if cfg!(windows) { "python" } else { "python3" })
            .current_dir(self.root)
            .args(["-c", script, event])
            .arg(path)
            .status();
        if !matches!(status,Ok(s) if s.success()) {
            eprintln!("Warning: failed to run {event} hooks");
        }
    }
}

#[cfg(test)]
mod tests;

mod context;
mod journal;
mod phase;
pub use journal::Session;
mod text;
