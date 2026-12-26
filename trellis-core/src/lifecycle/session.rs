use super::*;
use sha2::{Digest, Sha256};

fn key(raw: &str) -> String {
    let mut value = String::new();
    let mut invalid = false;
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() || "._-".contains(c) {
            value.push(c);
            invalid = false;
        } else if !invalid {
            value.push('_');
            invalid = true;
        }
    }
    let safe = value.trim_matches(['.', '_', '-']);
    if safe.is_empty() {
        hash(raw)
    } else {
        safe.chars().take(160).collect()
    }
}
pub(super) fn hash(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))[..24].to_string()
}

fn identity() -> Option<String> {
    let env = |k| {
        std::env::var(k)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    if let Some(id) = env("TRELLIS_CONTEXT_ID") {
        return Some(key(&id));
    }
    for (name, var) in [
        ("claude", "CLAUDE_CODE_SESSION_ID"),
        ("codex", "CODEX_THREAD_ID"),
        ("claude", "CLAUDE_SESSION_ID"),
        ("droid", "FACTORY_TRANSCRIPT_PATH"),
        ("droid", "DROID_TRANSCRIPT_PATH"),
    ] {
        if let Some(value) = env(var) {
            return Some(if var.ends_with("_PATH") {
                format!("{name}_transcript_{}", hash(&value))
            } else {
                format!("{name}_{}", key(&value))
            });
        }
    }
    None
}

impl Store<'_> {
    // Only use a fresh, unambiguous ticket for this command and checkout.
    pub(super) fn ticket(&self, command: &str, task: Option<&str>) -> Option<String> {
        if !matches!(command, "current" | "finish" | "start") {
            return None;
        }
        let mut candidates = std::collections::BTreeSet::new();
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.;
        let folder = self.runtime.join("shell-tickets");
        if folder.is_symlink() {
            return None;
        }
        let entries = fs::read_dir(folder).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|v| v != "json") {
                continue;
            }
            let Ok(ticket) = object(&path) else { continue };
            if ticket["expires_at_epoch"].as_f64().is_some_and(|n| n < now)
                || ticket["created_at_epoch"]
                    .as_f64()
                    .is_some_and(|n| now - n > 30.)
            {
                let _ = fs::remove_file(&path);
                continue;
            }
            if let Some(cwd) = ticket["cwd"].as_str().filter(|s| !s.is_empty()) {
                let Ok(cwd) = Path::new(cwd).canonicalize() else {
                    continue;
                };
                if !cwd.starts_with(self.root.canonicalize().ok()?) {
                    continue;
                }
            }
            let Some(id) = ticket["context_key"]
                .as_str()
                .filter(|id| component(id).is_ok())
            else {
                continue;
            };
            let Some(commands) = ticket["subcommands"].as_array() else {
                continue;
            };
            if commands.iter().any(|c| {
                c["name"] == command
                    && task.is_none_or(|name| {
                        c["task_ref"]
                            .as_str()
                            .and_then(|r| self.resolve(r).ok())
                            .as_deref()
                            == Some(name)
                    })
            }) {
                candidates.insert(id.to_owned());
            }
        }
        if candidates.len() == 1 {
            candidates.pop_first()
        } else {
            None
        }
    }
    fn session(&self, id: &str) -> PathBuf {
        self.runtime.join("sessions").join(format!("{id}.json"))
    }

    pub(super) fn activate_for(
        &self,
        id: &str,
        reference: &str,
        changes: &mut Changes,
    ) -> Result<()> {
        let path = self.session(id);
        fs::create_dir_all(self.runtime.join("sessions"))?;
        if path.is_symlink() {
            return Err("Refusing linked metadata".into());
        }
        let mut data = if path.try_exists()? {
            object(&path).unwrap_or_else(|_| json!({}))
        } else {
            json!({})
        };
        let platform = id.split('_').next().unwrap_or_default();
        data["platform"] = json!(if crate::project::PLATFORMS.contains(&platform) {
            platform
        } else {
            "session"
        });
        data["last_seen_at"] =
            json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        data["current_task"] = json!(reference);
        if data.get("current_run").is_none() {
            data["current_run"] = Value::Null;
        }
        changes.save(&path, &data)?;
        Ok(())
    }

    pub(super) fn activate(
        &self,
        command: &str,
        reference: &str,
        changes: &mut Changes,
    ) -> Result<bool> {
        let Some(id) = identity().or_else(|| self.ticket(command, reference.rsplit('/').next()))
        else {
            return Ok(false);
        };
        self.activate_for(&id, reference, changes)?;
        Ok(true)
    }

    pub fn start(&self, input: &str, allow_empty: bool) -> Result<()> {
        self.start_for_platform(input, allow_empty, None)
    }

    pub fn start_for_platform(
        &self,
        input: &str,
        allow_empty: bool,
        platform: Option<&str>,
    ) -> Result<()> {
        let mode = if let Some(p) = platform {
            if !crate::project::PLATFORMS.contains(&p) {
                return Err("Unsupported Trellis platform".into());
            }
            let (mode, diagnostic) = self.dispatch(p);
            if let Some(message) = diagnostic {
                eprintln!("{message}");
            }
            Some(mode)
        } else {
            None
        };
        let lock = self.task_lock()?;
        let name = self.resolve(input)?;
        let path = self.record(&name);
        let mut data = object(&path)?;
        if !allow_empty || platform.is_some() {
            for file in ["implement.jsonl", "check.jsonl"] {
                let manifest = path.with_file_name(file);
                if manifest.is_symlink() {
                    return Err(format!("Refusing linked context manifest: {file}").into());
                }
                if allow_empty || mode == Some(DispatchMode::Inline) {
                    continue;
                }
                if mode.is_some() && !manifest.is_file() {
                    return Err(format!("{file} is missing. Complete step 1.3.").into());
                }
                if !manifest.is_file() {
                    continue;
                }
                let text = fs::read_to_string(manifest)?;
                let valid = if mode.is_none() {
                    // Legacy callers only require one usable file or path in the manifest.
                    text.lines()
                        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
                        .any(|row| {
                            ["file", "path"]
                                .iter()
                                .any(|k| row[k].as_str().is_some_and(|v| !v.trim().is_empty()))
                        })
                } else {
                    let mut valid = false;
                    for line in text.lines().filter(|l| !l.trim().is_empty()) {
                        let row: Value = serde_json::from_str(line)?;
                        if row.get("_example").is_some() || row["type"] == "directory" {
                            continue;
                        }
                        let path = manage::entry_path(&row)?
                            .ok_or_else(|| format!("Missing file path in {file}"))?;
                        let path = manage::material_key(
                            self.root,
                            &format!("{TASKS}/{name}"),
                            &data,
                            path,
                        )?;
                        valid |= manage::checked_material(self.root, &path)?.is_file();
                    }
                    valid
                };
                if !valid {
                    return Err(format!(
                        "{file} has no curated entries. Complete step 1.3 or specify --platform for inline work. Use --allow-empty-context to override"
                    )
                    .into());
                }
            }
        }
        let mut changes = Changes::default();
        let reference = format!("{TASKS}/{name}");
        if !self.activate("start", &reference, &mut changes)? {
            eprintln!("No session identity; active task not persisted");
        }
        let old = data.clone();
        if data["status"] == "planning" {
            data["status"] = json!("in_progress");
        }
        let mut recorded_branch = None;
        if data["branch"].as_str().unwrap_or("").is_empty() {
            if let Some(branch) = self.branch() {
                recorded_branch = Some(branch.clone());
                data["branch"] = json!(branch);
            }
        }
        if data != old {
            changes.save(&path, &data)?;
        }
        changes.commit();
        if let Some(branch) = recorded_branch {
            if data["base_branch"].as_str().map(strip_blank) == Some(branch.as_str()) {
                eprintln!(
                    "Warning: '{branch}' is also this task's base_branch; a PR cannot target its own branch, and archive will refuse it."
                );
            }
        }
        println!("Started: {reference}");
        let _ = std::io::stdout().flush();
        drop(lock);
        self.hook("after_start", &path);
        Ok(())
    }

    pub fn bind(&self, input: &str) -> Result<()> {
        let lock = self.task_lock()?;
        let name = self.resolve(input)?;
        if object(&self.record(&name))?["status"] != "in_progress" {
            return Err("Only in_progress tasks can be bound".into());
        }
        let mut changes = Changes::default();
        let reference = format!("{TASKS}/{name}");
        if !self.activate("bind", &reference, &mut changes)? {
            return Err("No session identity".into());
        }
        changes.commit();
        drop(lock);
        println!("Current task: {reference}");
        Ok(())
    }

    fn session_id(&self, command: &str) -> Option<String> {
        identity().or_else(|| self.ticket(command, None))
    }

    fn parse_session_task(data: &Value) -> Option<String> {
        let reference = data["current_task"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        let normalized = normalize_rel_input(reference);
        let name = normalized.strip_prefix(".trellis/tasks/")?;
        component(name).ok()?;
        Some(name.to_owned())
    }

    pub(super) fn active_for(&self, id: &str) -> Result<Option<String>> {
        let path = self.session(id);
        if path.is_symlink() {
            return Err("Refusing linked metadata".into());
        }
        if !path.try_exists()? {
            return Ok(None);
        }
        // Tolerate corrupt JSON or legacy non-repo-relative references so `current`
        // reports no task instead of crashing, while `finish` can still clean up the file.
        let Ok(data) = object(&path) else {
            return Ok(None);
        };
        Ok(Self::parse_session_task(&data))
    }

    fn active(&self, command: &str) -> Result<Option<(String, String)>> {
        let Some(id) = self.session_id(command) else {
            return Ok(None);
        };
        Ok(self.active_for(&id)?.map(|name| (id, name)))
    }

    pub fn current(&self) -> Result<Value> {
        let Some((id, name)) = self.active("current")? else {
            return Ok(json!({"current_task":null,"source":"none","stale":false}));
        };
        let path = self.record(&name);
        let dir = self.root.join(TASKS).join(&name);
        if dir.is_symlink() {
            return Err("Linked task directory".into());
        }
        let mut result = json!({"source":format!("session:{id}"),"stale":!dir.is_dir()});
        let data=object(&path).unwrap_or_else(|e|{
            result["error"]=json!({"file":path,"reason":if path.exists(){"invalid_json"}else{"missing"},"message":e.to_string()});
            json!({})
        });
        result["current_task"] = json!({
            "dir":format!("{TASKS}/{name}"),"id":data["id"].as_str().or(data["name"].as_str()),
            "title":data["title"],"status":data["status"],"parent":data["parent"],
            "children":data.get("children").cloned().unwrap_or(json!([])),
            "branch":data["branch"],"base_branch":data["base_branch"]
        });
        Ok(result)
    }

    pub(super) fn finish_for(&self, id: &str) -> Result<()> {
        let lock = self.task_lock()?;
        let session_path = self.session(id);
        if session_path.is_symlink() {
            return Err("Refusing linked metadata".into());
        }
        if !session_path.try_exists()? {
            println!("No current task set");
            return Ok(());
        }
        let valid_name = object(&session_path)
            .ok()
            .and_then(|d| Self::parse_session_task(&d));
        fs::remove_file(&session_path)?;
        drop(lock);
        if let Some(name) = valid_name {
            println!("Cleared current task (was: {TASKS}/{name})");
            let _ = std::io::stdout().flush();
            let path = self.record(&name);
            if path.is_file()
                && !path.is_symlink()
                && !self.root.join(TASKS).join(&name).is_symlink()
            {
                self.hook("after_finish", &path);
            }
        } else {
            println!("Cleared invalid session state");
        }
        Ok(())
    }

    pub fn finish(&self) -> Result<()> {
        let Some(id) = self.session_id("finish") else {
            println!("No current task set");
            return Ok(());
        };
        self.finish_for(&id)
    }
}
