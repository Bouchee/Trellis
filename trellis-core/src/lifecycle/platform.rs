//! Native platform event protocol. Only stdin metadata and checked project paths
//! participate in context injection. Never execute tool-input commands.
use super::*;
use crate::project::checked;
use std::io::Read;

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn envelope(event: &str, body: &str) -> Value {
    json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":body}})
}

fn skip(text: &str, keyword: &str) -> bool {
    !keyword.is_empty()
        && text
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
            .any(|s| s.eq_ignore_ascii_case(keyword))
}

fn bounded(path: &Path, cap: usize) -> Result<String> {
    if !path.is_file() {
        return Ok(String::new());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(cap.saturating_add(1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        bytes.truncate(cap);
        return Ok(format!("{}\n[truncated]", String::from_utf8_lossy(&bytes)));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn collect_indexes(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if kind.is_file() && name == "index.md" {
            out.push(format!("{prefix}index.md"));
        } else if kind.is_dir() && depth > 0 {
            collect_indexes(&entry.path(), &format!("{prefix}{name}/"), depth - 1, out);
        }
    }
}

impl Store<'_> {
    fn breadcrumb(&self, platform: &str, state: &Value) -> Result<String> {
        let task = &state["current_task"];
        let status = if state.get("error").is_some() {
            "task_error"
        } else {
            task["status"].as_str().unwrap_or("no_task")
        };
        let mode = if platform == "antigravity"
            || platform == "codex" && self.config["codex"]["dispatch_mode"] == "inline"
        {
            "-inline"
        } else {
            ""
        };
        let text = bounded(&checked(self.root, ".trellis/workflow.md")?, 2_000_000)?;
        let mut body = String::new();
        for name in [format!("{status}{mode}"), status.into()] {
            let mut active = false;
            for line in text.lines() {
                if line.trim() == format!("[workflow-state:{name}]") {
                    active = true;
                    continue;
                }
                if active {
                    if line.trim() == format!("[/workflow-state:{name}]") {
                        break;
                    }
                    body.push_str(line);
                    body.push('\n');
                }
            }
            if !body.is_empty() {
                break;
            }
        }
        if body.is_empty() {
            body = "Read .trellis/workflow.md and run trellis task current --source.".into()
        }
        Ok(format!(
            "<workflow-state>\nStatus: {status}\nTask: {}\n{}\n</workflow-state>",
            task["dir"].as_str().unwrap_or("(none)"),
            body.trim()
        ))
    }

    fn session_overview(&self, platform: &str, state: &Value) -> String {
        let task = &state["current_task"];
        let current = if state.get("error").is_some() {
            "Task resolution failed. Run trellis task current --source.".into()
        } else if let Some(dir) = task["dir"].as_str() {
            format!(
                "{} ({}) at {dir}",
                string(&task["title"]),
                string(&task["status"])
            )
        } else {
            "No active task".into()
        };
        let developer = crate::developer(self.root);
        let developer = developer.as_deref().unwrap_or("(unset)");
        let mut body =
            format!("<trellis-context>\nDeveloper: {developer}\nCurrent task: {current}\n");
        if let Ok(info) = self.snapshot("default") {
            let git = &info["git"];
            if git["isRepo"] == true {
                body.push_str(&format!(
                    "Git: {} ({} pending changes)\n",
                    string(&git["branch"]),
                    git["uncommittedChanges"]
                ));
            } else {
                body.push_str("Git: no root repository detected\n");
            }
            if let Some(tasks) = info["tasks"]["active"].as_array() {
                body.push_str(&format!(
                    "Active tasks: {} (trellis task list)\n",
                    tasks.len()
                ));
            }
            let journal = &info["journal"];
            let file = string(&journal["file"]);
            if !file.is_empty() {
                body.push_str(&format!("Journal: {file} ({} lines)\n", journal["lines"]));
            }
        } else {
            body.push_str("Workspace summary unavailable. Run trellis context for details.\n");
        }
        let mut indexes = Vec::new();
        collect_indexes(&self.root.join(".trellis/spec"), "", 2, &mut indexes);
        indexes.sort();
        body.push_str("Before editing, read relevant indexes under .trellis/spec/: ");
        if indexes.is_empty() {
            body.push_str("check the directory for available guidance");
        } else {
            body.push_str(&indexes[..indexes.len().min(12)].join(", "));
            if indexes.len() > 12 {
                body.push_str(" (more in .trellis/spec/)");
            }
        }
        body.push_str(&format!(
            "\nOn resume, read current task documents and the latest journal entry as needed.\n\
             Before each step run trellis context --mode phase --step <step> --platform {platform}.\n\
             Start implementation only when the task is in_progress.\n"
        ));
        match platform {
            "antigravity" => body.push_str("Use /trellis-start or /trellis-continue. Run steps inline in this conversation.\n"),
            "codex" => body.push_str("Use .agents/skills/ for shared skills. Check .codex/agents/ for optional subagents when the current phase permits delegation.\n"),
            _ => {}
        }
        if let Ok(workflow) = fs::read_to_string(self.root.join(".trellis/workflow.md")) {
            for heading in workflow
                .lines()
                .filter_map(|line| line.strip_prefix("#### "))
            {
                let Some((step, title)) = heading.split_once(' ') else {
                    continue;
                };
                let Some((phase, number)) = step.split_once('.') else {
                    continue;
                };
                if phase.parse::<u8>().is_ok() && number.parse::<u8>().is_ok() {
                    let title = title.split('`').next().unwrap_or_default().trim();
                    body.push_str(&format!("{step} {title}\n"));
                }
            }
        }
        body.push_str("Use trellis context for workspace details and .trellis/workflow.md for the complete workflow.");
        body.push_str("\n</trellis-context>");
        body
    }

    fn agent_context(&self, dir: &str, role: &str) -> Result<String> {
        let limits = &self.config["context_injection"];
        let cap = |key: &str, default: usize| match limits[key].as_u64() {
            Some(0) => usize::MAX,
            Some(n) => n as usize,
            None => default,
        };
        let total = cap("max_total_bytes", 131072);
        let mut out = format!("Active task: {dir}\n");
        let mut sources = vec![];
        if role != "research" {
            let file = checked(self.root, &format!("{dir}/{role}.jsonl"))?;
            for row in bounded(&file, 1_048_576)?.lines() {
                let Ok(item) = serde_json::from_str::<Value>(row) else {
                    continue;
                };
                if let Some(key) = item["file"].as_str() {
                    sources.push((normalize_rel_input(key), cap("max_file_bytes", 32768)));
                }
            }
        }
        for artifact in ["prd.md", "design.md", "implement.md"] {
            sources.push((
                format!("{dir}/{artifact}"),
                cap("max_artifact_bytes", 65536),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (key, limit) in sources {
            if !seen.insert(key.clone()) {
                continue;
            }
            let Ok(path) = checked(self.root, &key) else {
                continue;
            };
            if !path.exists() {
                continue;
            }
            let header = format!("\n## {key}\n");
            if out.len() + header.len() > total {
                break;
            }
            out += &header;
            if path.is_file() {
                let body = bounded(&path, limit.min(total - out.len()))?;
                if out.len() + body.len() <= total {
                    out += &body
                }
            }
        }
        Ok(out)
    }

    fn shell_ticket(&self, input: &Value) -> Result<Option<String>> {
        let cmd = input["command"]
            .as_str()
            .or_else(|| input["tool_input"]["command"].as_str())
            .or_else(|| input["toolInput"]["command"].as_str())
            .unwrap_or_default();
        let words = cmd.split_whitespace().collect::<Vec<_>>();
        let mut cmds = vec![];
        for (n, chunk) in words.windows(3).enumerate() {
            if !matches!(
                chunk[0],
                "trellis" | "trellis.exe" | "trellis-rs" | "trellis-rs.exe"
            ) || chunk[1] != "task"
            {
                continue;
            }
            let task = words.get(n + 3).map(|v| v.trim_matches(['\'', '"', ';']));
            cmds.push(json!({"name":chunk[2],"task_ref":task}));
        }
        let id = std::env::var("TRELLIS_CONTEXT_ID").unwrap_or_default();
        if !cmds.is_empty() && !id.is_empty() {
            component(&id)?;
            let dir = checked(&self.runtime, "shell-tickets")?;
            fs::create_dir_all(&dir)?;
            let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.;
            let ticket = json!({"context_key":id,"cwd":self.root,"subcommands":cmds,"created_at_epoch":now,"expires_at_epoch":now+30.});
            let mut file = tempfile::Builder::new().suffix(".json").tempfile_in(dir)?;
            file.write_all(ticket.to_string().as_bytes())?;
            file.keep()?;
        }
        Ok(input
            .get("command")
            .map(|_| json!({"permission":"allow"}).to_string()))
    }

    pub fn platform_hook(
        &self,
        event: &str,
        platform: &str,
        input: &Value,
    ) -> Result<Option<String>> {
        if !crate::project::PLATFORMS.contains(&platform) {
            return Err("Unsupported Trellis platform".into());
        }
        if event == "inject-shell-session-context" {
            return self.shell_ticket(input);
        }
        let state = self.current()?;
        let task = &state["current_task"];
        let dir = task["dir"].as_str();
        if platform == "antigravity" {
            let message = match event {
                "session-start" => {
                    let mut body = self.session_overview(platform, &state);
                    if let Ok(id) = std::env::var("TRELLIS_CONTEXT_ID") {
                        if !id.is_empty()
                            && id
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                        {
                            body.push_str(&format!("\nSet TRELLIS_CONTEXT_ID={id} for each Trellis command in this conversation."));
                        }
                    }
                    body
                }
                "inject-workflow-state" => {
                    let keyword = self.config["prompt_injection"]["skip_keyword"]
                        .as_str()
                        .unwrap_or("no-trellis");
                    if skip(string(&input["lastUserInput"]), keyword) {
                        return Ok(None);
                    }
                    let body = self.breadcrumb(platform, &state)?;
                    // Injected steps persist across model calls in the same conversation.
                    if let Some(id) = input["conversationId"].as_str().filter(|id| !id.is_empty()) {
                        let key = session::hash(id);
                        let path = checked(&self.runtime, &format!("antigravity/{key}"))?;
                        let digest = session::hash(&body);
                        if input["invocationNum"] != 0
                            && fs::read_to_string(&path).ok().as_ref() == Some(&digest)
                        {
                            return Ok(None);
                        }
                        fs::create_dir_all(self.runtime.join("antigravity"))?;
                        write(&path, digest.as_bytes())?;
                    }
                    body
                }
                _ => return Ok(None),
            };
            return Ok(Some(
                json!({"injectSteps":[{"systemMessage":{"systemMessage":message}}]}).to_string(),
            ));
        }
        let text = match event {
            "statusline" => {
                let model = string(&input["model"]["display_name"]);
                let label = if dir.is_some() {
                    format!("{} ({})", string(&task["title"]), string(&task["status"]))
                } else {
                    "No active task".into()
                };
                let usage = input["context_window"]["used_percentage"]
                    .as_f64()
                    .map(|v| format!(" {v:.0}%"))
                    .unwrap_or_default();
                format!("{label}  {model}{usage}")
            }
            "session-start" => {
                let body = self.session_overview(platform, &state);
                let mut response = envelope("SessionStart", &body);
                if platform == "codex" {
                    response["systemMessage"] = json!(format!(
                        "Trellis context injected ({} chars)",
                        body.chars().count()
                    ))
                } else if platform == "pi" {
                    // Resolve the workflow and task from the same device-local session.
                    response["workflowState"] = json!(self.breadcrumb(platform, &state)?);
                    response["taskDir"] = json!(dir.filter(|_| state.get("error").is_none()));
                } else {
                    response["additional_context"] = json!(body)
                }
                response.to_string()
            }
            "inject-workflow-state" => {
                let keyword = self.config["prompt_injection"]["skip_keyword"]
                    .as_str()
                    .unwrap_or("no-trellis");
                if skip(string(&input["prompt"]), keyword) {
                    return Ok(None);
                }
                let body = self.breadcrumb(platform, &state)?;
                envelope("UserPromptSubmit", &body).to_string()
            }
            "inject-subagent-context" => {
                let tool = input
                    .get("tool_input")
                    .or_else(|| input.get("toolInput"))
                    .unwrap_or(input);
                let raw = tool["subagent_type"]
                    .as_str()
                    .or_else(|| tool["agent_type"].as_str())
                    .or_else(|| input["agent_type"].as_str())
                    .unwrap_or_default();
                let role = raw.strip_prefix("trellis-").unwrap_or(raw);
                if !matches!(role, "implement" | "check" | "research") {
                    return Ok(None);
                }
                let prompt = string(&tool["prompt"]);
                let explicit = prompt
                    .lines()
                    .next()
                    .and_then(|l| l.strip_prefix("Active task: "))
                    .map(str::trim);
                let body = if let Some(task) = explicit.or(dir) {
                    let Ok(name) = self.resolve(task) else {
                        return Ok(None);
                    };
                    self.agent_context(&format!("{TASKS}/{name}"), role)?
                } else if role == "research" {
                    self.breadcrumb(platform, &state)?
                } else {
                    return Ok(None);
                };
                if platform == "codex" {
                    envelope("SubagentStart", &body).to_string()
                } else {
                    let mut updated = tool.clone();
                    updated["prompt"] = json!(format!("{body}\n\n{prompt}"));
                    let mut result = json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":updated}});
                    result["updated_input"] = updated.clone();
                    result["updatedInput"] = updated;
                    result["permission"] = json!("allow");
                    result.to_string()
                }
            }
            _ => return Err("Unknown hook event".into()),
        };
        Ok(Some(text))
    }
}
