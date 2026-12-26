//! Native task lifecycle. Persist portable repository-relative references.
mod agent;
mod archive;
mod create;
mod linear;
mod manage;
mod platform;
mod relations;
mod runner;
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
#[cfg(test)]
const SESSIONS: &str = ".trellis/.runtime/sessions";

#[derive(Clone, Copy, PartialEq, Eq)]
enum DispatchMode {
    Inline,
    SubAgent,
}

impl Store<'_> {
    fn dispatch(&self, platform: &str) -> (DispatchMode, Option<String>) {
        use DispatchMode::*;
        let raw = &self.config[platform]["dispatch_mode"];
        let configured = raw.as_str().map(|s| s.trim().to_ascii_lowercase());
        let reason = match configured.as_deref() {
            None if raw.is_null() => None,
            Some("auto") => None,
            Some("inline") => return (Inline, None),
            Some("sub-agent") if platform == "antigravity" => Some("delegation unavailable"),
            Some("sub-agent") => None,
            _ => Some("invalid value"),
        };
        let mode = if reason.is_some() || platform == "antigravity" {
            Inline
        } else {
            SubAgent
        };
        (
            mode,
            reason.map(|why| format!("{platform}.dispatch_mode: {why}. Using inline.")),
        )
    }
}

pub struct Store<'a> {
    root: &'a Path,
    runtime: PathBuf,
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

// Both current and historical directory names can be resolved by their full slug.
fn dated_slug(name: &str) -> Option<&str> {
    let (first, rest) = name.split_once('-')?;
    let digits = |s: &str, len| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    let (month, rest) = if digits(first, 4) {
        rest.split_once('-')?
    } else {
        (first, rest)
    };
    let (day, slug) = rest.split_once('-')?;
    (digits(month, 2) && digits(day, 2) && !slug.is_empty()).then_some(slug)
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
        crate::project::check_format(root)?;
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
        let state = crate::state::base(root)?;
        let runtime = crate::project::checked(&state, ".runtime")?;
        crate::project::checked(&runtime, "sessions")?;
        let store = Self {
            root,
            config,
            runtime,
        };
        // Allow top-level `.trellis` or `.trellis/tasks` to be symlinks (#567/#414),
        // while keeping runtime session and archive directories unlinked.
        if root.join(".trellis/tasks/archive").is_symlink() {
            return Err("Refusing linked directory: .trellis/tasks/archive".into());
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
            if candidate.is_symlink()
                || candidate
                    .components()
                    .any(|p| p == std::path::Component::ParentDir)
            {
                return Err("Invalid absolute task path".into());
            }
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
        // An explicit, stale path must never select a different task by suffix.
        let allow_slug = input.trim() == name && dated_slug(&name).is_none();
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
            if allow_slug && dated_slug(&s) == Some(name.as_str()) {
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

    pub fn run_hook(&self, event: &str, path: &Path) {
        self.hook(event, path);
    }

    fn hook(&self, event: &str, path: &Path) {
        if let Some(commands) = self.config["hooks"][event].as_array() {
            for cmd in commands.iter().filter_map(Value::as_str) {
                if let Err(error) =
                    runner::run(self.root, path, cmd, std::time::Duration::from_secs(60))
                {
                    eprintln!("Warning: {event} hook failed: {error}");
                }
            }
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
