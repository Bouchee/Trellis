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
fn hash(raw: &str) -> String {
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
        ("dsh", "DSH_SESSION_ID"),
        ("claude", "CLAUDE_CODE_SESSION_ID"),
        ("codex", "CODEX_THREAD_ID"),
        ("gemini", "GEMINI_SESSION_ID"),
        ("qoder", "QODER_SESSION_ID"),
        ("kiro", "KIRO_SESSION_ID"),
        ("copilot", "COPILOT_SESSION_ID"),
        ("copilot", "COPILOT_SESSIONID"),
        ("claude", "CLAUDE_SESSION_ID"),
        ("snow", "SNOW_SESSION_ID"),
        ("cursor", "CURSOR_CONVERSATION_ID"),
        ("cursor", "CURSOR_CONVERSATIONID"),
        ("cursor", "CURSOR_TRANSCRIPT_PATH"),
        ("gemini", "GEMINI_TRANSCRIPT_PATH"),
        ("droid", "FACTORY_TRANSCRIPT_PATH"),
        ("droid", "DROID_TRANSCRIPT_PATH"),
        ("qoder", "QODER_TRANSCRIPT_PATH"),
        ("codebuddy", "CODEBUDDY_TRANSCRIPT_PATH"),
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
    fn ticket(&self, command: &str, task: Option<&str>) -> Option<String> {
        if !matches!(command, "current" | "finish" | "start") {
            return None;
        }
        let mut candidates = std::collections::BTreeSet::new();
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.;
        for dir in ["shell-tickets", "cursor-shell"] {
            let folder = self.root.join(".trellis/.runtime").join(dir);
            if folder.is_symlink() {
                continue;
            }
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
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
        }
        if candidates.len() == 1 {
            candidates.pop_first()
        } else {
            None
        }
    }
    fn session(&self, id: &str) -> PathBuf {
        self.root.join(SESSIONS).join(format!("{id}.json"))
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
        let path = self.session(&id);
        fs::create_dir_all(self.root.join(SESSIONS))?;
        let mut data = if path.try_exists()? {
            object(&path)?
        } else {
            json!({})
        };
        let platform = id.split('_').next().unwrap_or_default();
        data["platform"] = json!(match platform {
            "claude" | "codex" | "cursor" | "gemini" | "kiro" | "copilot" | "droid" | "qoder"
            | "dsh" | "snow" | "codebuddy" | "opencode" => platform,
            _ => "session",
        });
        data["last_seen_at"] =
            json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        data["current_task"] = json!(reference);
        if data.get("current_run").is_none() {
            data["current_run"] = Value::Null;
        }
        changes.save(&path, &data)?;
        Ok(true)
    }

    pub fn start(&self, input: &str, allow_empty: bool) -> Result<()> {
        let name = self.resolve(input)?;
        let path = self.record(&name);
        let mut data = object(&path)?;
        if !allow_empty {
            for file in ["implement.jsonl", "check.jsonl"] {
                let manifest = path.with_file_name(file);
                if manifest.is_file()
                    && !fs::read_to_string(manifest)?
                        .lines()
                        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
                        .any(|row| {
                            ["file", "path"]
                                .iter()
                                .any(|k| row[k].as_str().is_some_and(|v| !v.trim().is_empty()))
                        })
                {
                    return Err(format!(
                        "{file} has no curated entries; use --allow-empty-context to override"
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
        if data["branch"].as_str().unwrap_or("").is_empty() {
            if let Some(branch) = self.branch() {
                data["branch"] = json!(branch);
            }
        }
        if data != old {
            changes.save(&path, &data)?;
        }
        changes.commit();
        self.hook("after_start", &path);
        println!("Started: {reference}");
        Ok(())
    }

    pub fn bind(&self, input: &str) -> Result<()> {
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
        println!("Current task: {reference}");
        Ok(())
    }

    fn active(&self, command: &str) -> Result<Option<(String, String)>> {
        let Some(id) = identity().or_else(|| self.ticket(command, None)) else {
            return Ok(None);
        };
        let path = self.session(&id);
        if !path.try_exists()? {
            return Ok(None);
        }
        let data = object(&path)?;
        let Some(reference) = data["current_task"].as_str().filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let normalized = reference.replace('\\', "/");
        let name = normalized
            .strip_prefix(".trellis/tasks/")
            .ok_or("Invalid session path")?;
        component(name)?;
        Ok(Some((id, name.to_owned())))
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

    pub fn finish(&self) -> Result<()> {
        if let Some((id, name)) = self.active("finish")? {
            fs::remove_file(self.session(&id))?;
            let path = self.record(&name);
            if path.is_file() && !self.root.join(TASKS).join(&name).is_symlink() {
                self.hook("after_finish", &path);
            }
            println!("Cleared current task (was: {TASKS}/{name})");
        } else {
            println!("No current task set");
        }
        Ok(())
    }
}
