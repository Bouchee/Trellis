//! Serialize mutations across all checkouts sharing a physical task directory.
use super::*;
use crate::project::checked;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{File, TryLockError},
    time::{Duration, Instant},
};

impl Store<'_> {
    pub(super) fn task_lock(&self) -> Result<File> {
        let base = self.root.join(TASKS);
        fs::create_dir_all(&base)?;
        let tasks = base.canonicalize()?;
        let (home, _) = crate::state::notice_scope(self.root)?;
        let key = format!("{:x}", Sha256::digest(tasks.as_os_str().as_encoded_bytes()));
        let path = checked(&home, &format!("task-locks/v1/{key}.lock"))?;
        let dir = path.parent().unwrap();
        let mut ancestor = dir;
        while !ancestor.try_exists()? {
            ancestor = ancestor.parent().ok_or("Invalid task lock directory")?;
        }
        let project = self.root.canonicalize()?;
        let safe = |p: &Path| !p.starts_with(&project) && !p.starts_with(&tasks);
        if !safe(&ancestor.canonicalize()?)
            || dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err("Invalid task lock directory".into());
        }
        fs::create_dir_all(dir)?;
        if !safe(&dir.canonicalize()?) || path.is_symlink() {
            return Err("Unsafe task lock path".into());
        }
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::Error(e)) => return Err(e.into()),
                Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(2) => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                Err(TryLockError::WouldBlock) => {
                    return Err("TASK_LOCK_BUSY: retry the task command".into())
                }
            }
        }
    }

    // A dangling reference must not acquire an unrelated task when a name is reused.
    pub(super) fn check_new_name(&self, name: &str) -> Result<()> {
        let archive = self.root.join(TASKS).join("archive");
        if archive.is_symlink() {
            return Err("Refusing linked task archive".into());
        }
        if archive.try_exists()? {
            for entry in fs::read_dir(archive)? {
                let month = entry?;
                if month.file_type()?.is_dir() && month.path().join(name).try_exists()? {
                    return Err("Task already archived".into());
                }
            }
        }
        self.scan_relations(name, &Value::Null, true)?;
        Ok(())
    }

    // Check both directions: a missing children entry must not authorize a destructive write.
    pub(super) fn check_relations(&self, name: &str, data: &Value) -> Result<Vec<String>> {
        self.scan_relations(name, data, false)
    }

    pub(super) fn scan_relations(
        &self,
        name: &str,
        data: &Value,
        adding: bool,
    ) -> Result<Vec<String>> {
        let inconsistent = |other: &str| {
            format!("Inconsistent parent/children in {TASKS}/{name}/task.json and {TASKS}/{other}/task.json. Back up both records and reconcile them manually.")
        };
        let mut remaining = BTreeSet::new();
        if !data["children"].is_null() {
            for item in data["children"].as_array().ok_or("Invalid children")? {
                let child = item.as_str().ok_or("Invalid child")?;
                component(child)?;
                if child == name || child == "archive" || !remaining.insert(child) {
                    return Err(inconsistent(child).into());
                }
            }
        }
        let mut parent = data["parent"].as_str();
        if !data["parent"].is_null() {
            let p = parent.ok_or("Invalid parent")?;
            component(p)?;
            if p == name || remaining.contains(p) {
                return Err(inconsistent(p).into());
            }
        }
        let mut active = vec![];
        for entry in fs::read_dir(self.root.join(TASKS))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir()
                || entry.file_name() == "archive"
                || entry.file_name() == name
            {
                continue;
            }
            let file = entry.path().join("task.json");
            if !file.try_exists()? {
                continue;
            }
            let other = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid task name")?;
            let expected = remaining.remove(other.as_str());
            let record = match object(&file) {
                Ok(record) => record,
                // Only new work can proceed without proving the absence of reverse links.
                Err(e) if adding && !expected && parent != Some(&other) => {
                    eprintln!("[WARN] Skipping unreadable task {}: {e}", file.display());
                    continue;
                }
                Err(e) => return Err(format!("{}: {e}", file.display()).into()),
            };
            let invalid_links = !matches!(record["parent"], Value::String(_) | Value::Null)
                || match &record["children"] {
                    Value::Null => false,
                    Value::Array(ids) => ids.iter().any(|id| !id.is_string()),
                    _ => true,
                };
            if invalid_links {
                if !adding || expected || parent == Some(&other) || record["children"] == name {
                    return Err(inconsistent(&other).into());
                }
                eprintln!("[WARN] Invalid task links in {}", file.display());
            }
            let count = record["children"]
                .as_array()
                .map_or(0, |v| v.iter().filter(|c| *c == name).count());
            if (record["parent"] == name) != expected
                || count != usize::from(parent == Some(&other))
            {
                return Err(inconsistent(&other).into());
            }
            if parent == Some(&other) {
                parent = None;
            }
            if expected {
                active.push(other);
            }
        }
        if let Some(p) = parent {
            return Err(inconsistent(p).into());
        }
        for c in remaining {
            if !matches!(context::archived_child(self.root, name, c), Ok(Some(_))) {
                return Err(inconsistent(c).into());
            }
        }
        Ok(active)
    }
}
