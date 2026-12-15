//! Prepare immutable backups before changing the project. Directory moves are
//! reversible renames on the same filesystem; install::execute journals writes.
use super::*;

pub(super) fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

fn snapshot(root: &Path, key: &str, copy: Option<&Path>) -> Result<String> {
    let path = checked(root, key)?;
    let meta = fs::symlink_metadata(&path)?;
    if meta.is_file() {
        let bytes = fs::read(&path)?;
        if let Some(out) = copy {
            fs::create_dir_all(out.parent().ok_or("Missing backup parent")?)?;
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(out)?;
            std::io::Write::write_all(&mut file, &bytes)?;
            file.sync_all()?;
            file.set_permissions(meta.permissions())?;
        }
        return Ok(format!("file:{:x}", Sha256::digest(bytes)));
    }
    if !meta.is_dir() {
        return Err(format!("Unsupported migration path {key}").into());
    }
    if let Some(out) = copy {
        fs::create_dir_all(out)?;
    }
    let mut children = BTreeMap::new();
    for entry in fs::read_dir(path)? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| "Non-UTF8 migration path")?;
        let dest = copy.map(|p| p.join(&name));
        let sum = snapshot(root, &format!("{key}/{name}"), dest.as_deref())?;
        children.insert(name, sum);
    }
    Ok(format!(
        "dir:{}",
        digest(&serde_json::to_string(&children)?)
    ))
}

pub(super) fn fingerprint(root: &Path, key: &str) -> Result<String> {
    snapshot(root, key, None)
}

fn verify(root: &Path, expected: &BTreeMap<String, Option<String>>) -> Result<()> {
    for (key, want) in expected {
        let path = checked(root, key)?;
        if path.try_exists()? {
            if fs::metadata(&path)?.permissions().readonly() {
                return Err(format!("Read-only target: {key}").into());
            }
            if Some(fingerprint(root, key)?) != *want {
                return Err(format!("Target changed: {key}").into());
            }
        } else if want.is_some() {
            return Err(format!("Target disappeared: {key}").into());
        }
    }
    Ok(())
}

#[derive(Default)]
struct Undo {
    renames: Vec<(PathBuf, PathBuf)>,
    dirs: Vec<PathBuf>,
}
impl Undo {
    fn relocate(&mut self, src: PathBuf, dest: PathBuf) -> Result<()> {
        let mut missing = vec![];
        for p in dest.parent().ok_or("Missing parent")?.ancestors() {
            if p.try_exists()? {
                break;
            }
            missing.push(p.to_owned());
        }
        for p in missing.into_iter().rev() {
            fs::create_dir(&p)?;
            self.dirs.push(p);
        }
        if dest.try_exists()? || dest.is_symlink() {
            return Err(format!("Migration collision: {}", dest.display()).into());
        }
        fs::rename(&src, &dest)?;
        self.renames.push((src, dest));
        Ok(())
    }

    fn rollback(&self) -> Vec<PathBuf> {
        let mut failed = vec![];
        for (src, dest) in self.renames.iter().rev() {
            if src.exists() || src.is_symlink() || fs::rename(dest, src).is_err() {
                failed.push(src.clone())
            }
        }
        for p in self.dirs.iter().rev() {
            let _ = fs::remove_dir(p);
        }
        failed
    }
}

fn apply_batch(
    root: &Path,
    backup: &Path,
    moves: &[Migration],
    write: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut undo = Undo::default();
    let run = || -> Result<()> {
        for (i, m) in moves.iter().enumerate() {
            let src = checked(root, &m.source)?;
            if fingerprint(root, &m.source)? != m.digest {
                return Err("Migration source changed".into());
            }
            let dest = if let Some(key) = &m.target {
                let path = checked(root, key)?;
                if let Some(sum) = &m.existing {
                    if fingerprint(root, key)? != *sum {
                        return Err("Migration destination changed".into());
                    }
                    undo.relocate(path.clone(), backup.join(format!("displaced-{i}")))?;
                }
                path
            } else {
                backup.join(format!("removed-{i}"))
            };
            undo.relocate(src, dest)?;
        }
        write()
    };
    if let Err(e) = run() {
        let failed = undo.rollback();
        return Err(format!(
            "Update failed: {e}. Backup: {}. Unrestored moves: {failed:?}",
            backup.display()
        )
        .into());
    }
    Ok(())
}

impl Plan {
    pub(super) fn apply(
        self,
        root: &Path,
        mut hashes: Value,
        installed: Option<String>,
        raw: Option<String>,
        to: &str,
        no_backup: bool,
    ) -> Result<String> {
        if !self.blocked.is_empty() {
            return Err(format!(
                "Resolve conflicts before updating: {}",
                self.blocked.join(", ")
            )
            .into());
        }
        let mut writes = BTreeMap::new();
        let mut expected = BTreeMap::new();
        let mut occupied = Vec::<String>::new();
        let mut actions = vec![];
        for m in &self.moves {
            for key in std::iter::once(&m.source).chain(m.target.iter()) {
                if occupied.iter().any(|p| under(p, key) || under(key, p)) {
                    return Err(format!("Overlapping migrations: {key}").into());
                }
                occupied.push(key.clone());
            }
            expected.insert(m.source.clone(), Some(m.digest.clone()));
            if let Some(dest) = &m.target {
                expected.insert(dest.clone(), m.existing.clone());
            }
            let entries = hashes.as_object_mut().ok_or("Missing hashes")?;
            let keys: Vec<_> = entries
                .keys()
                .filter(|p| under(p, &m.source) || m.target.as_ref().is_some_and(|d| under(p, d)))
                .cloned()
                .collect();
            for k in keys {
                if let Some(value) = entries.remove(&k) {
                    if under(&k, &m.source) {
                        if let Some(dest) = &m.target {
                            entries.insert(k.replacen(&m.source, dest, 1), value);
                        }
                    }
                }
            }
            actions.push(json!({"from":m.source,"to":m.target}));
        }
        for item in self.changes {
            let key = item.path;
            if occupied.iter().any(|p| under(&key, p)) {
                continue;
            }
            if item.category == "deleted" || (item.category == "modified" && item.action == "skip")
            {
                continue;
            }
            if item.action == "create .new" {
                let copy = format!("{key}.new");
                if let Some(body) = read(root, &copy)? {
                    if body == item.desired {
                        continue;
                    }
                    return Err(format!("Refusing to replace existing {copy}").into());
                }
                expected.insert(copy.clone(), None);
                writes.insert(copy, item.desired);
                continue;
            }
            if !key.contains(".gitignore") || hashes.get(&key).is_some() {
                hashes[&key] = json!(hash(&item.desired));
            }
            if item.category != "unchanged" {
                expected.insert(key.clone(), item.previous.map(|s| format!("file:{s}")));
                writes.insert(key, item.desired);
            }
        }
        let prior = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        let mut receipt = json!({"__version":2,"hashes":hashes});
        if prior.as_ref().is_some_and(|v| v["antigravity"] == true) {
            receipt["antigravity"] = json!(true);
        }
        if prior.as_ref() != Some(&receipt) {
            writes.insert(RECEIPT.into(), serde_json::to_string_pretty(&receipt)?);
        }
        if installed.as_deref().map(str::trim) != Some(to) {
            writes.insert(VERSION.into(), to.into());
        }
        if writes.is_empty() && self.moves.is_empty() {
            return Ok("No changes needed.".into());
        }
        for (key, old) in [(RECEIPT, raw), (VERSION, installed)] {
            expected.insert(key.into(), old.map(|s| format!("file:{}", digest(&s))));
        }
        let workflow = checked(root, ".trellis")?;
        let lock_path = checked(root, ".trellis/.update.lock")?;
        let _lock = tempfile::Builder::new()
            .prefix(".update.lock")
            .rand_bytes(0)
            .tempfile_in(&workflow)
            .map_err(|e| format!("Cannot acquire {}: {e}", lock_path.display()))?;
        verify(root, &expected)?;
        if no_backup {
            if !self.moves.is_empty() || !self.cleanup_dirs.is_empty() {
                return Err("Migrations require a recovery manifest".into());
            }
            let count = writes.len();
            install::execute(root, writes)?;
            return Ok(format!("Updated {count} files without a backup."));
        }
        let temp = tempfile::Builder::new()
            .prefix(".backup-")
            .tempdir_in(workflow)?;
        let files = temp.path().join("files");
        for (key, sum) in &expected {
            if let Some(sum) = sum {
                if snapshot(root, key, Some(&files.join(key)))? != *sum {
                    return Err(format!("Backup changed: {key}").into());
                }
            }
        }
        let mut after = expected.clone();
        for (name, body) in &writes {
            after.insert(name.clone(), Some(format!("file:{}", digest(body))));
        }
        for m in &self.moves {
            after.insert(m.source.clone(), None);
        }
        let native = self
            .moves
            .iter()
            .any(|m| m.source == ".trellis/scripts/task.py" && m.target.is_none())
            && writes.contains_key(".trellis/.format-version");
        let manifest = json!({"before":expected,"writes":writes.keys().collect::<Vec<_>>(),"migrations":actions,
        "cleanup_dirs":self.cleanup_dirs,"native_after":if native {Some(after)} else {None}});
        let recovery = if native {
            format!(
                "\nRestore SHA256: {:x}",
                Sha256::digest(serde_json::to_vec_pretty(&manifest)?)
            )
        } else {
            String::new()
        };
        fs::write(
            temp.path().join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        verify(root, &expected)?;
        let backup = temp.keep();
        let count = writes.len();
        apply_batch(root, &backup, &self.moves, || {
            install::execute(root, writes)
        })?;
        for key in &self.cleanup_dirs {
            if let Ok(path) = checked(root, key) {
                // A concurrent addition must never be removed.
                if let Err(err) = fs::remove_dir(path) {
                    eprintln!("Kept {key}: {err}");
                }
            }
        }
        Ok(format!(
            "Updated {count} files, {} migrations. Backup: {}{recovery}",
            self.moves.len(),
            backup.display()
        ))
    }
}

/// Restore only a native transition whose manifest was pinned at apply time.
pub fn restore_migration(root: &Path, backup: &str, sha: &str, apply: bool) -> Result<String> {
    if !backup.starts_with(".backup-") || backup.contains(['/', '\\']) {
        return Err("Expected .backup-* directory name".into());
    }
    let dir = checked(root, &format!(".trellis/{backup}"))?;
    let data = fs::read(checked(&dir, "manifest.json")?)?;
    if format!("{:x}", Sha256::digest(&data)) != sha {
        return Err("Backup manifest checksum mismatch".into());
    }
    let doc: Value = serde_json::from_slice(&data)?;
    let before: BTreeMap<String, Option<String>> = serde_json::from_value(doc["before"].clone())?;
    let after: BTreeMap<String, Option<String>> =
        serde_json::from_value(doc["native_after"].clone())?;
    if before.keys().ne(after.keys()) || !before.contains_key(".trellis/scripts/task.py") {
        return Err("Not a native migration backup".into());
    }
    let files = checked(&dir, "files")?;
    let workflow = checked(root, ".trellis")?;
    let _lock = if apply {
        Some(
            tempfile::Builder::new()
                .prefix(".update.lock")
                .rand_bytes(0)
                .tempfile_in(&workflow)?,
        )
    } else {
        None
    };
    verify(root, &after)?;
    let dirs: Vec<String> = match doc.get("cleanup_dirs") {
        Some(value) => serde_json::from_value(value.clone())?,
        None => vec![],
    };
    for key in &dirs {
        if !cleanup::DIRS.contains(&key.as_str()) {
            return Err("Invalid cleanup directory".into());
        }
        let path = checked(root, key)?;
        if path.try_exists()? && !path.is_dir() {
            return Err(format!("Restore collision: {key}").into());
        }
    }
    for (key, sum) in &before {
        let retired_marker = protected(key)
            && sum.is_some()
            && after[key].is_none()
            && cleanup::marker(&files, key)?.is_some();
        if (protected(key) && !retired_marker)
            || key.split('/').any(|p| p.eq_ignore_ascii_case(".git"))
        {
            return Err("Protected restore path".into());
        }
        if let Some(sum) = sum {
            if !sum.starts_with("file:") || fingerprint(&files, key)? != *sum {
                return Err(format!("Invalid backup: {key}").into());
            }
        }
    }
    if !apply {
        return Ok(format!(
            "Verified {} paths. No files written.",
            before.len()
        ));
    }
    let temp = tempfile::tempdir_in(workflow)?;
    let mut undo = Undo::default();
    let result = (|| -> Result<()> {
        for key in dirs.iter().rev() {
            let path = checked(root, key)?;
            if !path.try_exists()? {
                fs::create_dir(&path)?;
                undo.dirs.push(path);
            }
        }
        for (i, (key, sum)) in before.iter().enumerate() {
            let path = checked(root, key)?;
            let stage = temp.path().join(format!("restore-{i}"));
            if let Some(sum) = sum {
                if snapshot(&files, key, Some(&stage))? != *sum {
                    return Err("Backup changed".into());
                }
            }
            if let Some(live) = &after[key] {
                if fingerprint(root, key)? != *live {
                    return Err("Project changed".into());
                }
                undo.relocate(path.clone(), temp.path().join(format!("current-{i}")))?;
            }
            if sum.is_some() {
                undo.relocate(stage, path)?;
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        if !undo.rollback().is_empty() {
            return Err(format!("{e}. Recovery files: {}", temp.keep().display()).into());
        }
        return Err(e);
    }
    Ok(format!("Restored {} paths.", before.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_write_restores_migration_and_displaced_target() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let backup = root.join("backup");
        fs::create_dir(&backup)?;
        fs::write(root.join("original"), "edited")?;
        fs::write(root.join("target"), "template")?;
        let moves = [Migration {
            source: "original".into(),
            target: Some("target".into()),
            digest: fingerprint(root, "original")?,
            existing: Some(fingerprint(root, "target")?),
        }];
        let err = apply_batch(root, &backup, &moves, || {
            assert_eq!(fs::read_to_string(root.join("target"))?, "edited");
            Err("injected failure".into())
        })
        .unwrap_err();
        assert!(err.to_string().contains("injected failure"));
        assert_eq!(fs::read_to_string(root.join("original"))?, "edited");
        assert_eq!(fs::read_to_string(root.join("target"))?, "template");
        Ok(())
    }

    #[test]
    fn failed_backup_or_stale_plan_leaves_original_intact() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("source"), "old")?;
        let expected = BTreeMap::from([("source".into(), Some(fingerprint(root, "source")?))]);
        fs::write(root.join("source"), "changed")?;
        assert!(verify(root, &expected).is_err());
        fs::write(root.join("backup"), "occupied")?;
        assert!(snapshot(root, "source", Some(&root.join("backup"))).is_err());
        assert_eq!(fs::read_to_string(root.join("source"))?, "changed");
        assert_eq!(fs::read_to_string(root.join("backup"))?, "occupied");
        Ok(())
    }
}
