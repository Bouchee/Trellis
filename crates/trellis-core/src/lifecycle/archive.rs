use super::*;

impl Store<'_> {
    fn check_branch(&self, data: &Value) -> Result<()> {
        let Some(base) = data["base_branch"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Ok(());
        };
        let branch = data["branch"].as_str().unwrap_or("").trim();
        if branch.is_empty() && !self.git(&["remote"]).unwrap_or_default().is_empty() {
            return Err("No branch recorded; use --skip-branch-validation to override".into());
        }
        if branch == base
            && self
                .git(&["show-ref", "--verify", &format!("refs/heads/{branch}")])
                .is_ok()
        {
            return Err(
                "Branch and base_branch are identical; use --skip-branch-validation to override"
                    .into(),
            );
        }
        Ok(())
    }

    fn clear_sessions(&self, source: &str, changes: &mut Changes) -> Result<()> {
        let sessions = self.root.join(SESSIONS);
        if !sessions.try_exists()? {
            return Ok(());
        }
        for entry in fs::read_dir(sessions)? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(session) = object(&path) else { continue };
            if let Some(reference) = session["current_task"].as_str() {
                if reference.replace('\\', "/") == source
                    || Path::new(reference) == self.root.join(source)
                {
                    changes.replace(&path, None)?;
                }
            }
        }
        Ok(())
    }

    fn commit_archive(&self, name: &str, source: &str, paths: &mut Vec<String>) -> Result<()> {
        if !self.git(&["ls-files", "--", source])?.is_empty() {
            paths.push(source.to_owned());
        }
        let mut add = vec!["add", "-A", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.git(&add)?;
        let message = format!("chore(task): archive {name}");
        let mut commit = vec!["commit", "--only", "-m", &message, "--"];
        commit.extend(paths.iter().map(String::as_str));
        self.git(&commit)?;
        Ok(())
    }

    pub fn archive(&self, input: &str, no_commit: bool, skip_validation: bool) -> Result<String> {
        let name = self.resolve(input)?;
        let now = Local::now();
        let source = format!("{TASKS}/{name}");
        let month = format!("{TASKS}/archive/{}", now.format("%Y-%m"));
        let dest = format!("{month}/{name}");
        let target = self.root.join(&dest);
        let folder = self.root.join(&month);
        if folder.is_symlink() || target.is_symlink() || target.try_exists()? {
            return Err("Archive destination exists or is linked".into());
        }
        let path = self.record(&name);
        let mut data = object(&path)?;
        if !skip_validation {
            self.check_branch(&data)?;
        }
        let mut paths = vec![dest.clone()];
        let mut changes = Changes::default();
        if let Some(children) = data["children"].as_array() {
            for child in children {
                let child = child.as_str().ok_or("Invalid child name")?;
                component(child)?;
                let dir = self.root.join(TASKS).join(child);
                if child == name || child == "archive" || dir.is_symlink() {
                    return Err("Invalid child directory".into());
                }
                let file = self.record(child);
                if !file.try_exists()? {
                    continue;
                }
                let mut record = object(&file)?;
                if record["parent"] == name {
                    record["parent"] = Value::Null;
                    changes.save(&file, &record)?;
                    paths.push(format!("{TASKS}/{child}/task.json"));
                }
            }
        }
        data["status"] = json!("completed");
        data["completedAt"] = json!(now.format("%Y-%m-%d").to_string());
        changes.save(&path, &data)?;
        self.clear_sessions(&source, &mut changes)?;
        fs::create_dir_all(folder)?;
        fs::rename(self.root.join(&source), &target)?;
        changes.commit();

        // A Git failure after the move leaves the archive available for recovery.
        if !no_commit
            && self.config["session_auto_commit"] != false
            && self.root.join(".git").exists()
        {
            if let Err(e) = self.commit_archive(&name, &source, &mut paths) {
                return Err(format!("Archived at {dest}, but Git commit failed: {e}").into());
            }
        }
        self.hook("after_archive", &target.join("task.json"));
        Ok(dest)
    }
}
