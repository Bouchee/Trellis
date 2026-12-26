use super::*;
use std::io::Write;

pub(super) fn receipt(root: &Path) -> Result<Value> {
    let path = checked(root, RECEIPT)?;
    if path.try_exists()? {
        let data: Value = serde_json::from_slice(&fs::read(path)?)?;
        if data["__version"] == 2 && data["hashes"].is_object() {
            return Ok(data);
        }
    }
    Ok(json!({"__version":2,"hashes":{}}))
}

pub(super) fn hashes(root: &Path) -> Result<Value> {
    Ok(receipt(root)?["hashes"].take())
}

fn identity(files: &mut Files, root: &Path, name: &str) -> Result<()> {
    if checked(&crate::state::initial(root)?, ".developer")?.try_exists()? {
        return Ok(());
    }
    // Render into an empty project so identity files participate in the same transaction.
    let temp = tempfile::tempdir()?;
    fs::create_dir(temp.path().join(".trellis"))?;
    crate::init_developer(temp.path(), name)?;
    for key in [
        ".trellis/.developer".to_owned(),
        format!(".trellis/workspace/{name}/index.md"),
        format!(".trellis/workspace/{name}/journal-1.md"),
    ] {
        let path = temp.path().join(&key);
        if path.is_file() {
            files.insert(key, (fs::read_to_string(path)?, false));
        }
    }
    Ok(())
}

fn write_file(
    path: &Path,
    content: &[u8],
    perms: Option<fs::Permissions>,
    executable: bool,
) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("No parent")?)?;
    tmp.write_all(content)?;
    if let Some(perms) = perms {
        tmp.as_file().set_permissions(perms)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !path.exists() {
            tmp.as_file()
                .set_permissions(fs::Permissions::from_mode(if executable {
                    0o755
                } else {
                    0o644
                }))?;
        }
    }
    #[cfg(not(unix))]
    let _ = executable;
    if path.exists() {
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}

struct Change {
    path: PathBuf,
    old: Option<(Vec<u8>, fs::Permissions)>,
    new: String,
    executable: bool,
}
impl Change {
    fn prepare(root: &Path, key: &str, new: String) -> Result<Option<Self>> {
        let path = checked(root, key)?;
        let old = if path.try_exists()? {
            let bytes = fs::read(&path)?;
            if bytes == new.as_bytes() {
                return Ok(None);
            }
            Some((bytes, fs::metadata(&path)?.permissions()))
        } else {
            None
        };
        let executable =
            key.starts_with(".trellis/scripts/") && (key.ends_with(".py") || key.ends_with(".sh"));
        Ok(Some(Self {
            path,
            old,
            new,
            executable,
        }))
    }

    fn apply(&self, dirs: &mut Vec<PathBuf>) -> Result<()> {
        let parent = self.path.parent().ok_or("No parent")?;
        let mut missing = vec![];
        for dir in parent.ancestors() {
            if dir.is_symlink() {
                return Err("Linked directory".into());
            }
            if dir.try_exists()? {
                break;
            }
            missing.push(dir);
        }
        for dir in missing.into_iter().rev() {
            fs::create_dir(dir)?;
            dirs.push(dir.to_owned());
        }
        if self.path.is_symlink() || self.path.try_exists()? != self.old.is_some() {
            return Err("Target changed during install".into());
        }
        if let Some((old, _)) = &self.old {
            if fs::read(&self.path)? != *old {
                return Err("Contents changed during install".into());
            }
        }
        write_file(
            &self.path,
            self.new.as_bytes(),
            self.old.as_ref().map(|(_, p)| p.clone()),
            self.executable,
        )
    }
    fn restore(&self) -> Result<()> {
        if fs::read(&self.path)? != self.new.as_bytes() {
            return Err("File changed since installation".into());
        }
        if let Some((bytes, perms)) = &self.old {
            write_file(&self.path, bytes, Some(perms.clone()), false)?;
        } else {
            fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

pub(super) fn execute(root: &Path, mut writes: BTreeMap<String, String>) -> Result<()> {
    let mut plan = vec![];
    let receipt = writes.remove(RECEIPT);
    let version = writes.remove(VERSION);
    for (key, body) in writes
        .into_iter()
        .chain(receipt.map(|body| (RECEIPT.into(), body)))
        .chain(version.map(|body| (VERSION.into(), body)))
    {
        if let Some(change) = Change::prepare(root, &key, body)? {
            plan.push(change);
        }
    }
    let mut dirs = vec![];
    for (i, change) in plan.iter().enumerate() {
        if let Err(e) = change.apply(&mut dirs) {
            for done in plan[..i].iter().rev() {
                if let Err(err) = done.restore() {
                    eprintln!("Restore {} failed: {err}", done.path.display());
                }
            }
            for dir in dirs.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
            return Err(format!("Failed to write {}: {e}", change.path.display()).into());
        }
    }
    Ok(())
}

// AGENTS.md may contain user instructions before and after the Trellis block.
fn managed_block(existing: &str, template: &str) -> Result<String> {
    const START: &str = "<!-- TRELLIS:START -->";
    const END: &str = "<!-- TRELLIS:END -->";
    if existing.matches(START).count() != 1 || existing.matches(END).count() != 1 {
        return Err("AGENTS.md must have exactly one Trellis block to replace it".into());
    }
    let begin = existing.find(START).ok_or("Missing block start")?;
    let end = existing[begin..]
        .find(END)
        .ok_or("Malformed Trellis block")?
        + begin
        + END.len();
    let mut result = existing.to_owned();
    result.replace_range(begin..end, template.trim_end());
    Ok(result)
}

fn confirm(key: &str) -> Result<bool> {
    eprint!("Replace modified {key} with the template? [y/N] ");
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

pub(super) fn apply(
    root: &Path,
    mut files: Files,
    existing: Existing,
    user: Option<&str>,
    replace_spec: bool,
    workflow: Option<Value>,
) -> Result<usize> {
    let mut receipt = receipt(root)?;
    // Record selection separately because the user may already own hooks.json.
    if files.contains_key(".agents/hooks.json") {
        receipt["antigravity"] = json!(true);
    }
    if let Some(origin) = workflow {
        receipt["workflow"] = origin;
    }
    let tracked = &mut receipt["hashes"];
    if replace_spec {
        tracked
            .as_object_mut()
            .ok_or("Missing hashes")?
            .retain(|k, _| !k.starts_with(".trellis/spec/"));
    }
    let mut writes = BTreeMap::new();
    if let Some(name) = user {
        identity(&mut files, root, name)?;
    }
    for (key, (mut text, managed)) in files {
        let path = checked(root, &key)?;
        if path.try_exists()? {
            if !path.is_file() {
                return Err(format!("Not a file: {key}").into());
            }
            if key == ".gitattributes" {
                let old = fs::read_to_string(&path)?;
                if old.lines().any(|l| {
                    l.split_once("journal-*.md").is_some_and(|(_, tail)| {
                        tail.split_whitespace().next() == Some("merge=union")
                    })
                }) {
                    continue;
                }
                let sep = if old.ends_with('\n') { "\n" } else { "\n\n" };
                text = format!("{old}{sep}{text}");
            } else if key == VERSION && fs::read_to_string(&path)?.trim() != text.trim() {
                return Err("Existing version differs; use update instead of init".into());
            } else if !managed {
                continue;
            } else {
                let current = fs::read(&path)?;
                let owned = tracked.get(&key).is_some();
                let force = owned && matches!(existing, Existing::Force);
                if !force {
                    if std::str::from_utf8(&current).is_ok_and(|old| hash(old) == hash(&text)) {
                        continue;
                    }
                    if !owned || matches!(existing, Existing::Keep) {
                        eprintln!("Kept existing file: {key}");
                        continue;
                    }
                }
                if key == "AGENTS.md" {
                    match managed_block(std::str::from_utf8(&current)?, &text) {
                        Ok(merged) => text = merged,
                        Err(err) if force => return Err(err),
                        Err(err) => {
                            eprintln!("Kept {key}: {err}");
                            continue;
                        }
                    }
                } else if key.starts_with(".codex/agents/") || key == ".claude/settings.json" {
                    text = update::render(&key, std::str::from_utf8(&current)?, text).0;
                }
                if !force && (current == text.as_bytes() || !confirm(&key)?) {
                    continue;
                }
            }
        }
        if managed {
            tracked[&key] = json!(hash(&text));
        }
        writes.insert(key, text);
    }
    let count = tracked.as_object().ok_or("Invalid hash manifest")?.len();
    writes.insert(RECEIPT.into(), serde_json::to_string_pretty(&receipt)?);
    let state = crate::state::initial(root)?;
    let mut local_identity = None;
    if state != root.join(".trellis") {
        if let Some(body) = writes.remove(".trellis/.developer") {
            fs::create_dir_all(&state)?;
            let mut file = tempfile::NamedTempFile::new_in(&state)?;
            file.write_all(body.as_bytes())?;
            local_identity = Some(file.persist_noclobber(checked(&state, ".developer")?)?);
        }
    }
    let result = (|| -> Result<()> {
        if !root.join(".trellis/tasks").exists()
            && !writes.keys().any(|p| p.starts_with(".trellis/tasks/"))
        {
            let tasks = checked(root, ".trellis/tasks")?;
            let created = !root.join(".trellis").exists();
            fs::create_dir_all(&tasks)?;
            if let Err(err) = execute(root, writes) {
                let _ = fs::remove_dir(tasks);
                if created {
                    let _ = fs::remove_dir(root.join(".trellis"));
                }
                return Err(err);
            }
        } else {
            execute(root, writes)?;
        }
        Ok(())
    })();
    if let Err(err) = result {
        if let Some(file) = local_identity {
            drop(file);
            fs::remove_file(state.join(".developer"))?;
        }
        return Err(err);
    }
    Ok(count)
}
