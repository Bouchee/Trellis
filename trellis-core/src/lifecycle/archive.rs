use super::*;

impl Store<'_> {
    fn check_branch(&self, data: &Value, skip: bool) -> Result<()> {
        let branch = data["branch"].as_str().map(strip_blank).unwrap_or("");
        if !branch.is_empty()
            && self.is_git_worktree()
            && self
                .git(&["show-ref", "--verify", &format!("refs/heads/{branch}")])
                .is_err()
        {
            eprintln!(
                "Warning: recorded branch '{branch}' no longer exists locally (likely merged and deleted)."
            );
        }
        if skip {
            return Ok(());
        }
        let Some(base) = data["base_branch"]
            .as_str()
            .map(strip_blank)
            .filter(|s| !s.is_empty())
        else {
            return Ok(());
        };
        if !branch.is_empty() && branch == base {
            return Err(
                "Branch and base_branch are identical; use --skip-branch-validation to override"
                    .into(),
            );
        }
        if branch.is_empty() && !self.git(&["remote"]).unwrap_or_default().is_empty() {
            return Err("No branch recorded; use --skip-branch-validation to override".into());
        }
        Ok(())
    }

    fn clear_sessions(&self, source: &str, changes: &mut Changes) -> Result<()> {
        let sessions = self.runtime.join("sessions");
        if !sessions.try_exists()? {
            return Ok(());
        }
        let target_abs = self.root.join(source);
        let target_real = target_abs.canonicalize().ok();
        let name = source.strip_prefix(".trellis/tasks/").unwrap_or(source);
        for entry in fs::read_dir(sessions)? {
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(session) = object(&path) else { continue };
            if let Some(reference) = session["current_task"].as_str() {
                let norm = normalize_rel_input(reference);
                let norm_rel = norm
                    .strip_prefix("tasks/")
                    .map(|rest| format!("{TASKS}/{rest}"))
                    .unwrap_or_else(|| norm.clone());
                let matches_rel = norm_rel == source || norm == name;
                let ref_path = Path::new(reference.trim());
                let matches_abs = ref_path.is_absolute()
                    && (ref_path == target_abs
                        || target_real
                            .as_ref()
                            .is_some_and(|r| ref_path.canonicalize().ok().as_ref() == Some(r)));
                if matches_rel || matches_abs {
                    changes.replace(&path, None)?;
                }
            }
        }
        Ok(())
    }

    fn commit_archive(&self, name: &str, source: &str, paths: &mut Vec<String>) -> Result<()> {
        let source_was_tracked = !self.git(&["ls-files", "--", source])?.is_empty();
        if source_was_tracked {
            paths.push(source.to_owned());
        }
        let mut add = vec!["add", "-A", "--"];
        add.extend(paths.iter().map(String::as_str));
        let (ok, _, err) = self.git_retry_index_lock(&add)?;
        if !ok {
            if is_git_ignored_error(&err) {
                print_gitignore_warning(paths);
                if !source_was_tracked {
                    return Ok(());
                }
                return Err(
                    "Archive moved on disk, but tracked source paths are ignored by .gitignore; resolve `git status` before continuing"
                        .into(),
                );
            }
            return Err(err.into());
        }
        let mut diff = vec!["diff", "--cached", "--quiet", "--"];
        diff.extend(paths.iter().map(String::as_str));
        let (clean, _, _) = self.git_output(&diff)?;
        if clean {
            return Ok(());
        }
        let message = format!("chore(task): archive {name}");
        let mut commit = vec!["commit", "--only", "-m", &message, "--"];
        commit.extend(paths.iter().map(String::as_str));
        let (ok, _, err) = self.git_retry_index_lock(&commit)?;
        if !ok {
            return Err(err.into());
        }
        Ok(())
    }

    pub fn archive(&self, input: &str, no_commit: bool, skip_validation: bool) -> Result<String> {
        self.archive_task(input, no_commit, skip_validation, true)
    }

    pub fn archive_task(
        &self,
        input: &str,
        no_commit: bool,
        skip_validation: bool,
        run_hooks: bool,
    ) -> Result<String> {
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
        self.check_branch(&data, skip_validation)?;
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
        if !no_commit && self.auto_commit_enabled() && self.is_git_worktree() {
            if let Err(e) = self.commit_archive(&name, &source, &mut paths) {
                return Err(format!("Archived at {dest}, but Git commit failed: {e}").into());
            }
        }
        if run_hooks {
            self.hook("after_archive", &target.join("task.json"));
        }
        Ok(dest)
    }
}
