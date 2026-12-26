//! Metadata, task links and context manifests. Keep writes repo-relative.
use super::*;
use crate::project::checked;

// Store::open permits shared .trellis and tasks roots. Still check every descendant.
pub(super) fn checked_material(root: &Path, key: &str) -> Result<PathBuf> {
    if let Some(path) = key.strip_prefix(".trellis/tasks/") {
        return checked(&root.join(TASKS), path);
    }
    if key == ".trellis/workflow.md" || key.starts_with(".trellis/spec/") {
        return checked(&root.join(".trellis"), &key[".trellis/".len()..]);
    }
    checked(root, key)
}

pub(super) fn entry_path(row: &Value) -> Result<Option<String>> {
    let mut result = None;
    for k in ["file", "path"] {
        if let Some(raw) = row.get(k) {
            let path = normalize_rel_input(raw.as_str().ok_or("Expected a context file path")?);
            if path.is_empty() {
                continue;
            }
            if result.as_ref().is_some_and(|previous| previous != &path) {
                return Err("Conflicting file and path".into());
            }
            result = Some(path);
        }
    }
    Ok(result)
}

// Resolve a manifest reference, never a task command. Keep historical files untouched.
pub(super) fn material_key(root: &Path, dir: &str, owner: &Value, key: String) -> Result<String> {
    let Some(tail) = key.strip_prefix(".trellis/tasks/") else {
        return Ok(key);
    };
    let child = tail.split('/').next().unwrap_or_default();
    if child == "archive" {
        return Ok(key);
    }
    let name = dir.rsplit('/').next().unwrap_or_default();
    let original = format!("{TASKS}/{child}");
    if name == child && dir.starts_with(".trellis/tasks/archive/") {
        return Ok(rewrite(&key, &original, dir).unwrap_or(key));
    }
    if !owner["children"]
        .as_array()
        .is_some_and(|ids| ids.iter().filter(|id| *id == child).count() == 1)
    {
        return Ok(key);
    }
    let archived = context::archived_child(root, name, child)?;
    if checked_material(root, &original)?.try_exists()? {
        let record = checked_material(root, &format!("{original}/task.json"))?;
        if archived.is_some() || object(&record)?["parent"] != name {
            return Err(format!("Conflicting child evidence source: {original}").into());
        }
        return Ok(key);
    }
    if let Some(dest) = archived {
        let resolved = rewrite(&key, &original, &dest).ok_or("Invalid archived material path")?;
        checked_material(root, &resolved)?;
        return Ok(resolved);
    }
    Ok(key)
}

fn rows(file: &Path, root: &Path, dir: &str, owner: &Value) -> Result<Vec<Value>> {
    if !file.try_exists()? {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for (index, line) in fs::read_to_string(file)?.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(line)
            .map_err(|e| format!("{}:{} {e}", file.display(), index + 1))?;
        if !row.is_object() || row.get("_example").is_some() {
            return Err(
                format!("Invalid context entry in {}:{}", file.display(), index + 1).into(),
            );
        }
        let mut row = row;
        let key = entry_path(&row)?.ok_or("Missing context file path")?;
        row["file"] = Value::String(material_key(root, dir, owner, key)?);
        out.push(row);
    }
    Ok(out)
}

fn rewrite(path: &str, old: &str, new: &str) -> Option<String> {
    let clean = path.replace('\\', "/");
    let tail = clean.strip_prefix(old)?;
    (tail.is_empty() || tail.starts_with('/')).then(|| format!("{new}{tail}"))
}

impl Store<'_> {
    fn task_dir(&self, input: &str) -> Result<String> {
        let norm = normalize_rel_input(input);
        if let Some(tail) = norm.strip_prefix(".trellis/tasks/archive/") {
            if tail.split('/').count() != 2
                || !checked_material(self.root, &format!("{norm}/task.json"))?.is_file()
            {
                return Err("Invalid archive directory".into());
            }
            return Ok(norm);
        }
        let key = format!("{TASKS}/{}", self.resolve(input)?);
        checked_material(self.root, &format!("{key}/task.json"))?;
        Ok(key)
    }

    pub fn add_context(
        &self,
        input: &str,
        file: &str,
        path: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        let _lock = self.task_lock()?;
        let dir = self.task_dir(input)?;
        let file = file.strip_suffix(".jsonl").unwrap_or(file);
        component(file)?;
        let manifest = checked_material(self.root, &format!("{dir}/{file}.jsonl"))?;
        let owner = object(&checked_material(self.root, &format!("{dir}/task.json"))?)?;
        let mut key = material_key(self.root, &dir, &owner, normalize_rel_input(path))?;
        let target = checked_material(self.root, &key)?;
        let mut row = json!({"reason":reason.unwrap_or("Added manually")});
        if target.is_dir() {
            row["type"] = json!("directory");
        } else if !target.is_file() {
            return Err(format!("Context path not found: {key}").into());
        }
        if rows(&manifest, self.root, &dir, &owner)?
            .iter()
            .any(|r| r["file"] == key)
        {
            return Ok(());
        }
        if row["type"] == "directory" {
            key.push('/');
        }
        row["file"] = json!(key);
        let mut text = if manifest.try_exists()? {
            fs::read_to_string(&manifest)?
        } else {
            String::new()
        };
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n')
        }
        text += &format!("{row}\n");
        write(&manifest, text.as_bytes())?;
        println!("Added {key}");
        Ok(())
    }

    pub fn context_entries(&self, input: &str, validate: bool) -> Result<String> {
        let dir = self.task_dir(input)?;
        let owner = object(&checked_material(self.root, &format!("{dir}/task.json"))?)?;
        let mut output = vec![];
        for name in ["implement.jsonl", "check.jsonl"] {
            let file = checked_material(self.root, &format!("{dir}/{name}"))?;
            if !file.try_exists()? {
                continue;
            }
            let mut count = 0;
            for row in rows(&file, self.root, &dir, &owner)? {
                if row.get("file").is_none() {
                    continue;
                }
                let key = row["file"].as_str().ok_or("Expected a context file path")?;
                if validate {
                    let target = checked_material(self.root, key)?;
                    let directory = row["type"] == "directory";
                    if (directory && !target.is_dir()) || (!directory && !target.is_file()) {
                        return Err(format!("Invalid {name} path: {key}").into());
                    }
                } else {
                    output.push(format!(
                        "{name} {key}  {}",
                        row["reason"].as_str().unwrap_or_default()
                    ))
                }
                count += 1;
            }
            if validate && count == 0 {
                return Err(format!("{name}: zero curated entries").into());
            }
            output.push(format!("{name}: {count} entries"));
        }
        if validate {
            output.push("All validations passed".into())
        }
        Ok(output.join("\n"))
    }

    pub fn set_field(
        &self,
        input: &str,
        field: &str,
        key: Option<&str>,
        value: &str,
    ) -> Result<()> {
        let _lock = self.task_lock()?;
        let dir = self.task_dir(input)?;
        let file = checked_material(self.root, &format!("{dir}/task.json"))?;
        let mut data = object(&file)?;
        if field == "meta" {
            let key = key
                .filter(|k| !k.trim().is_empty())
                .ok_or("Missing metadata key")?;
            if data["meta"].is_null() {
                data["meta"] = json!({});
            }
            data["meta"]
                .as_object_mut()
                .ok_or("Invalid metadata")?
                .insert(key.to_owned(), json!(value));
        } else {
            if !matches!(field, "branch" | "base_branch" | "scope") || strip_blank(value).is_empty()
            {
                return Err("Invalid task field".into());
            }
            if field != "scope"
                && (value.starts_with('-')
                    || !self.git_output(&["check-ref-format", "--branch", value])?.0)
            {
                return Err("Invalid branch name".into());
            }
            data[field] = json!(value);
        }
        let mut changes = Changes::default();
        changes.save(&file, &data)?;
        changes.commit();
        Ok(())
    }

    pub fn link(&self, parent: &str, child: &str, add: bool) -> Result<()> {
        let _lock = self.task_lock()?;
        let parent = self.resolve(parent)?;
        let child = self.resolve(child)?;
        let p = checked(&self.root.join(TASKS), &format!("{parent}/task.json"))?;
        let c = checked(&self.root.join(TASKS), &format!("{child}/task.json"))?;
        let mut pd = object(&p)?;
        let mut cd = object(&c)?;
        self.check_relations(&parent, &pd)?;
        self.check_relations(&child, &cd)?;
        if add
            && (parent == child
                || !pd["parent"].is_null()
                || cd["children"].as_array().is_some_and(|v| !v.is_empty()))
        {
            return Err(
                "Only a root can adopt a leaf task; task trees are limited to two levels".into(),
            );
        }
        if !cd["parent"].is_null() && cd["parent"] != parent {
            return Err("Child already belongs to a different parent".into());
        }
        if pd["children"].is_null() {
            pd["children"] = json!([])
        }
        let children = pd["children"].as_array_mut().ok_or("Invalid children")?;
        if add {
            if !children.contains(&json!(child)) {
                children.push(json!(child))
            }
            cd["parent"] = json!(parent);
        } else {
            if !children.contains(&json!(child)) {
                return Err("Child not linked".into());
            }
            children.retain(|s| *s != child);
            cd["parent"] = Value::Null;
        }
        let mut changes = Changes::default();
        changes.save(&p, &pd)?;
        changes.save(&c, &cd)?;
        changes.commit();
        Ok(())
    }

    pub fn archived(&self, month: Option<&str>) -> Result<Vec<String>> {
        let archive = checked_material(self.root, ".trellis/tasks/archive")?;
        let mut list = vec![];
        if let Some(m) = month {
            component(m)?
        }
        if archive.is_dir() {
            for entry in fs::read_dir(archive)? {
                let entry = entry?;
                let m = entry.file_name().to_string_lossy().into_owned();
                if !entry.file_type()?.is_dir() || month.is_some_and(|t| t != m) {
                    continue;
                }
                for task in fs::read_dir(checked_material(
                    self.root,
                    &format!("{TASKS}/archive/{m}"),
                )?)? {
                    let task = task?;
                    if task.file_type()?.is_dir() {
                        let key =
                            format!("{TASKS}/archive/{m}/{}", task.file_name().to_string_lossy());
                        if checked_material(self.root, &format!("{key}/task.json"))?.is_file() {
                            list.push(key)
                        }
                    }
                }
            }
        }
        list.sort();
        Ok(list)
    }

    pub fn rename_task(&self, input: &str, slug: &str, dry: bool) -> Result<String> {
        let _lock = self.task_lock()?;
        let name = self.resolve(input)?;
        let record = object(&self.record(&name))?;
        let active = self.check_relations(&name, &record)?;
        if record["children"]
            .as_array()
            .is_some_and(|children| children.len() != active.len())
        {
            return Err("Cannot rename a task referenced by archived children".into());
        }
        let prefix = name
            .get(..5)
            .filter(|s| s.as_bytes()[2] == b'-')
            .ok_or("Expected dated task")?;
        let slug = create::slug("", Some(slug.into()), prefix)?;
        let new = format!("{prefix}-{slug}");
        let old_ref = format!("{TASKS}/{name}");
        let new_ref = format!("{TASKS}/{new}");
        let from = checked_material(self.root, &old_ref)?;
        let to = checked_material(self.root, &new_ref)?;
        if to.try_exists()? {
            return Err("Task destination exists".into());
        }
        self.check_new_name(&new)?;
        let mut changes = Changes::default();
        for entry in fs::read_dir(self.root.join(TASKS))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() || entry.file_name() == "archive" {
                continue;
            }
            let key = format!("{TASKS}/{}", entry.file_name().to_string_lossy());
            let file = checked_material(self.root, &format!("{key}/task.json"))?;
            if !file.is_file() {
                continue;
            }
            let mut task = object(&file)?;
            let before = task.clone();
            if key == old_ref {
                task["id"] = json!(slug);
                task["name"] = json!(slug);
            }
            if task["parent"] == name {
                task["parent"] = json!(new)
            }
            if let Some(children) = task["children"].as_array_mut() {
                for item in children.iter_mut().filter(|v| **v == name) {
                    *item = json!(new)
                }
            }
            if before != task && !dry {
                changes.save(&file, &task)?;
            }
            for kind in ["implement", "check"] {
                let manifest = checked_material(self.root, &format!("{key}/{kind}.jsonl"))?;
                if !manifest.is_file() {
                    continue;
                }
                let mut text = String::new();
                let mut changed = false;
                for line in fs::read_to_string(&manifest)?.lines() {
                    if let Ok(mut row) = serde_json::from_str::<Value>(line) {
                        if let Some(path) = entry_path(&row)?
                            .as_deref()
                            .and_then(|p| rewrite(p, &old_ref, &new_ref))
                        {
                            for k in ["file", "path"] {
                                if row.get(k).is_some() {
                                    row[k] = json!(path);
                                }
                            }
                            text += &row.to_string();
                            text.push('\n');
                            changed = true;
                            continue;
                        }
                    }
                    text += line;
                    text.push('\n');
                }
                if changed && !dry {
                    changes.replace(&manifest, Some(text.as_bytes()))?
                }
            }
        }
        let sessions = checked(&self.runtime, "sessions")?;
        if sessions.is_dir() {
            for file in fs::read_dir(sessions)? {
                let path = file?.path();
                if path.extension().is_none_or(|v| v != "json") {
                    continue;
                }
                let Ok(mut doc) = object(&path) else { continue };
                if doc["current_task"]
                    .as_str()
                    .is_some_and(|s| normalize_rel_input(s) == old_ref)
                    && !dry
                {
                    doc["current_task"] = json!(new_ref);
                    changes.save(&path, &doc)?;
                }
            }
        }
        let legacy = checked(&self.root.join(".trellis"), ".current-task")?;
        if legacy.is_file() && normalize_rel_input(&fs::read_to_string(&legacy)?) == old_ref && !dry
        {
            changes.replace(&legacy, Some(format!("{new_ref}\n").as_bytes()))?;
        }
        if !dry {
            fs::rename(from, to)?;
            changes.commit();
        }
        Ok(new_ref)
    }
}
