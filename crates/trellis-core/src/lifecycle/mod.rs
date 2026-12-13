//! Native task lifecycle. Persist portable repository-relative references.
mod archive;
mod create;
mod manage;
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

fn is_blank_char(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001C}'..='\u{001F}' | '\u{FEFF}')
}

fn strip_blank(s: &str) -> &str {
    s.trim_matches(is_blank_char)
}

fn normalize_rel_input(input: &str) -> String {
    let mut s = input.trim().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_owned();
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn config_bool(value: &Value, default: bool) -> bool {
    if value.is_null() {
        return default;
    }
    if let Some(b) = value.as_bool() {
        return b;
    }
    if let Some(n) = value.as_i64() {
        return match n {
            1 => true,
            0 => false,
            _ => default,
        };
    }
    if let Some(s) = value.as_str() {
        return match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" | "on" => true,
            "false" | "no" | "0" | "off" => false,
            _ => default,
        };
    }
    default
}

fn is_git_ignored_error(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("ignored by")
}

fn print_gitignore_warning(paths: &[String]) {
    eprintln!("[WARN] git add failed because .trellis/ paths are ignored by your .gitignore.");
    eprintln!("[WARN] Skipping auto-commit. Files remain written on disk; git was not touched.");
    for p in paths {
        eprintln!("[WARN]   {p}");
    }
    eprintln!(
        "[WARN] Set `session_auto_commit: false` in .trellis/config.yaml or ignore only runtime subpaths."
    );
    eprintln!(
        "[WARN] Do NOT use `git add -f .trellis/` -- it pulls in backups, worktrees, and runtime caches."
    );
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
        if config_path.is_symlink() {
            return Err("Refusing linked config file: .trellis/config.yaml".into());
        }
        let config = if config_path.try_exists()? {
            match fs::read(&config_path).and_then(|bytes| {
                serde_yaml_ng::from_slice::<Value>(&bytes).map_err(std::io::Error::other)
            }) {
                Ok(v) if v.is_object() || v.is_null() => v,
                Ok(_) => {
                    eprintln!("[WARN] Invalid .trellis/config.yaml root object; using defaults");
                    Value::Null
                }
                Err(e) => {
                    eprintln!("[WARN] Could not parse .trellis/config.yaml: {e}; using defaults");
                    Value::Null
                }
            }
        } else {
            Value::Null
        };
        let store = Self { root, config };
        // Allow top-level `.trellis` or `.trellis/tasks` to be symlinks (#567/#414),
        // while keeping runtime session and archive directories unlinked.
        for p in [".trellis/.runtime", SESSIONS, ".trellis/tasks/archive"] {
            if root.join(p).is_symlink() {
                return Err(format!("Refusing linked directory: {p}").into());
            }
        }
        Ok(store)
    }

    fn auto_commit_enabled(&self) -> bool {
        config_bool(&self.config["session_auto_commit"], true)
    }

    fn git_output(&self, args: &[&str]) -> Result<(bool, String, String)> {
        let out = Command::new("git")
            .current_dir(self.root)
            .arg("--literal-pathspecs")
            .args(args)
            .output()?;
        Ok((
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).trim().to_owned(),
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    }

    fn git_retry_index_lock(&self, args: &[&str]) -> Result<(bool, String, String)> {
        let mut res = self.git_output(args)?;
        for delay_ms in [500_u64, 1000] {
            if res.0 || !res.2.to_ascii_lowercase().contains("index.lock") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            res = self.git_output(args)?;
        }
        Ok(res)
    }

    fn is_git_worktree(&self) -> bool {
        self.git_output(&["rev-parse", "--is-inside-work-tree"])
            .is_ok_and(|(ok, out, _)| ok && out.eq_ignore_ascii_case("true"))
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        let (ok, stdout, stderr) = self.git_output(args)?;
        if !ok {
            return Err(stderr.into());
        }
        Ok(stdout)
    }
    fn branch(&self) -> Option<String> {
        self.git(&["branch", "--show-current"])
            .ok()
            .filter(|s| !s.is_empty())
    }

    fn resolve(&self, input: &str) -> Result<String> {
        let base = self.root.join(TASKS);
        let normalized = normalize_rel_input(input);
        let raw_path = Path::new(input.trim());
        let norm_path = Path::new(&normalized);
        let name: String = if raw_path.is_absolute() || norm_path.is_absolute() {
            let candidate = if raw_path.is_absolute() {
                raw_path
            } else {
                norm_path
            };
            let rel = candidate
                .strip_prefix(&base)
                .ok()
                .map(Path::to_path_buf)
                .or_else(|| {
                    let real_base = base.canonicalize().ok()?;
                    let real_cand = candidate.canonicalize().ok()?;
                    real_cand
                        .strip_prefix(&real_base)
                        .ok()
                        .map(Path::to_path_buf)
                })
                .or_else(|| {
                    let real_root = self.root.canonicalize().ok()?;
                    let real_cand = candidate.canonicalize().ok()?;
                    real_cand
                        .strip_prefix(real_root.join(TASKS))
                        .ok()
                        .map(Path::to_path_buf)
                })
                .ok_or_else(|| format!("Task outside {TASKS}: {input}"))?;
            rel.to_str().ok_or("Invalid path")?.replace('\\', "/")
        } else {
            normalized
                .strip_prefix(".trellis/tasks/")
                .unwrap_or(&normalized)
                .to_owned()
        };
        component(&name)?;
        let mut found = vec![];
        for entry in fs::read_dir(&base)? {
            let entry = entry?;
            let s = entry.file_name().to_string_lossy().into_owned();
            let record = entry.path().join("task.json");
            if s == "archive"
                || !entry.file_type()?.is_dir()
                || record.is_symlink()
                || !record.is_file()
            {
                continue;
            }
            if s == name {
                return Ok(s);
            }
            if s.ends_with(&format!("-{name}")) {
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

    // Reuse Trellis's existing bounded process-tree runner only for configured hooks,
    // routing any child output to stderr so CLI stdout stays clean.
    pub fn run_hook(&self, event: &str, path: &Path) {
        self.hook(event, path);
    }

    fn hook(&self, event: &str, path: &Path) {
        if self.config["hooks"][event]
            .as_array()
            .is_none_or(|a| a.is_empty())
        {
            return;
        }
        let script="import sys; from pathlib import Path; sys.path.insert(0,'.trellis/scripts'); from common.task_utils import run_task_hooks; run_task_hooks(sys.argv[1],Path(sys.argv[2]),Path.cwd())";
        let output = Command::new(if cfg!(windows) { "python" } else { "python3" })
            .current_dir(self.root)
            .args(["-c", script, event])
            .arg(path)
            .output();
        match output {
            Ok(out) => {
                if !out.stdout.is_empty() {
                    let _ = std::io::stderr().write_all(&out.stdout);
                }
                if !out.stderr.is_empty() {
                    let _ = std::io::stderr().write_all(&out.stderr);
                }
                if !out.status.success() {
                    eprintln!("Warning: failed to run {event} hooks");
                }
            }
            Err(_) => eprintln!("Warning: failed to run {event} hooks"),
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
