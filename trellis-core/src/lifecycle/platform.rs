//! Native platform event protocol. Only stdin metadata and checked project paths
//! participate in context injection. Never execute tool-input commands.
use super::agent::Parent;
use super::*;
use crate::project::checked;
use sha2::{Digest, Sha256};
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
    fn breadcrumb(&self, platform: &str, state: &Value, parent: Option<&Parent>) -> Result<String> {
        let task = &state["current_task"];
        let status = if state.get("error").is_some() {
            "task_error"
        } else {
            task["status"].as_str().unwrap_or("no_task")
        };
        let (mode, diagnostic) = self.dispatch(platform);
        let inline = mode == DispatchMode::Inline && matches!(status, "planning" | "in_progress");
        let text = bounded(
            &manage::checked_material(self.root, ".trellis/workflow.md")?,
            2_000_000,
        )?;
        let mut body = String::new();
        let name = if inline {
            format!("{status}-inline")
        } else {
            status.to_owned()
        };
        {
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
        }
        if body.is_empty() {
            body = "Read .trellis/workflow.md and run trellis task current --source.".into();
            if inline {
                body.push_str(" Run inline. Require plan approval before implementation.");
            }
        }
        if matches!(status, "planning" | "no_task" | "in_progress") {
            // Locally edited workflows can retain a previous release's numbered steps.
            let revision = format!("{:x}", Sha256::digest(text.as_bytes()));
            body.insert_str(0,&format!("Workflow: .trellis/workflow.md ({}). Follow project approvals.\n\
                Before creating or linking a child, review the parent's current PRD, plan and evidence. Resolve conflicts before writing.\n", &revision[..12]));
        }
        if let Some(message) = diagnostic {
            if !body.ends_with('\n') {
                body.push('\n');
            }
            body.push_str(&message);
        }
        let parent_line = parent
            .map(|info| {
                let advice = if info.revision == "unavailable" {
                    "Parent requirements unavailable. Pause related writes."
                } else {
                    "Review the current parent requirements before changes."
                };
                format!("Parent: {}\n{advice}\n", info.path)
            })
            .unwrap_or_default();
        Ok(format!(
            "<workflow-state>\nStatus: {status}\nTask: {}\n{parent_line}{}\n</workflow-state>",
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
        let parent_at = body.len();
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
        let workflow = manage::checked_material(self.root, ".trellis/workflow.md")
            .and_then(|path| bounded(&path, 2_000_000))
            .unwrap_or_default();
        body.push_str(
            "\nOn resume, read current task documents and the latest journal entry as needed.\n",
        );
        if phase::has_steps(&workflow) {
            body.push_str(&format!("Before each step run trellis context --mode phase --step <step> --platform {platform}.\n"));
        } else {
            body.push_str("Read .trellis/workflow.md directly. Follow local steps and approvals. Do not assume numbered steps.\n");
        }
        body.push_str("Start implementation only when the task is in_progress.\n");
        match platform {
            "antigravity" => body.push_str("Use /trellis-start or /trellis-continue. Run steps inline in this conversation.\n"),
            _ if self.dispatch(platform).0 == DispatchMode::Inline => body.push_str("Run steps inline in this conversation.\n"),
            "codex" => body.push_str("Use .agents/skills/ for shared skills. Check .codex/agents/ for optional subagents when the current phase permits delegation.\n"),
            _ => {}
        }
        if !workflow.is_empty() {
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
        if let Some(parent) = agent::parent_path(task) {
            let line = format!("Parent: {parent}\n");
            let line = if body.chars().count() + line.chars().count() < 2000 {
                &line
            } else {
                "Parent: see trellis context --json\n"
            };
            body.insert_str(parent_at, line);
        }
        body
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
        Ok(None)
    }

    // The last project and last notice share one record per host session.
    // Cache failures always favor replay over suppressing potentially lost context.
    fn repeated_notice(
        &self,
        platform: &str,
        input: &Value,
        body: Option<&str>,
        parent: Option<&Parent>,
    ) -> Result<bool> {
        let ag = platform == "antigravity";
        let id = if ag {
            string(&input["conversationId"]).to_owned()
        } else {
            std::env::var("TRELLIS_CONTEXT_ID").unwrap_or_default()
        };
        if id.trim().is_empty() || platform == "pi" {
            return Ok(false);
        }
        let (home, root) = crate::state::notice_scope(self.root)?;
        let key = format!(
            "workflow-state/v1/{platform}/{:x}",
            Sha256::digest(id.as_bytes())
        );
        let path = checked(&home, &format!("{key}.json"))?;
        let lock_path = checked(&home, &format!("{key}.lock"))?;
        let dir = path.parent().ok_or("Missing cache directory")?;
        // Resolve existing ancestors before creating anything through a path alias.
        let mut ancestor = dir;
        while !ancestor.try_exists()? {
            ancestor = ancestor.parent().ok_or("Missing cache parent")?;
        }
        let project = self.root.canonicalize()?;
        if ancestor.canonicalize()?.starts_with(&project)
            || dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Ok(false);
        }
        fs::create_dir_all(dir)?;
        if dir.canonicalize()?.starts_with(project) {
            return Ok(false);
        }
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.lock()?;
        let old = bounded(&path, 1024)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_default();
        let dirty = body.is_none();
        let digest = body.map(|text| {
            let inline = self.dispatch(platform).0 == DispatchMode::Inline;
            let key = match parent {
                Some(p) => json!([inline, text, p.path, p.revision]),
                None => json!([inline, text]),
            };
            format!("{:x}", Sha256::digest(key.to_string()))
        });
        let mut next = json!({"v":1,"root":root,"digest":digest,"dirty":dirty});
        let mut repeated = !dirty
            && old["v"] == 1
            && old["root"] == root
            && old["dirty"] == false
            && old["digest"] == next["digest"];
        if ag {
            let seq = input["invocationNum"].as_u64();
            repeated &= seq.is_some()
                && seq
                    == old["lastInvocation"]
                        .as_u64()
                        .and_then(|n| n.checked_add(1));
            next["lastInvocation"] = json!(seq);
        }
        if old != next {
            write(&path, &serde_json::to_vec(&next)?)?;
        }
        Ok(repeated)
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
        let tool = input
            .get("tool_input")
            .or_else(|| input.get("toolInput"))
            .unwrap_or(input);
        let prompt = string(&tool["prompt"]);
        if event == "inject-subagent-context" {
            let raw = tool["subagent_type"]
                .as_str()
                .or_else(|| tool["agent_type"].as_str())
                .or_else(|| input["agent_type"].as_str())
                .unwrap_or_default();
            let Some(role @ ("implement" | "check" | "research")) = raw.strip_prefix("trellis-")
            else {
                return Ok(None);
            };
            // SubagentStart may not carry the delegation. Never guess from the host session.
            let Some(task) = prompt
                .lines()
                .next()
                .and_then(|s| s.strip_prefix("Active task:"))
                .map(str::trim)
            else {
                if platform != "codex" {
                    return Ok(None);
                }
                let hint = format!("Use the delegated Active task path. Run trellis context --mode agent --role {role} --platform codex --task <dir> --json. Stop if the path is missing.");
                return Ok(Some(envelope("SubagentStart", &hint).to_string()));
            };
            let data = self.agent_context(Some(task), role, platform)?;
            let body = string(&data["body"]);
            let response = if platform == "codex" {
                envelope("SubagentStart", body)
            } else {
                let mut updated = tool.clone();
                updated["prompt"] = json!(format!("{body}\n\n{prompt}"));
                json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":updated}})
            };
            return Ok(Some(response.to_string()));
        }
        let state = match self.current() {
            Ok(state) => state,
            Err(_) if matches!(event, "inject-workflow-state" | "session-start") => {
                json!({"error":true})
            }
            Err(err) => return Err(err),
        };
        let task = &state["current_task"];
        let dir = task["dir"].as_str();
        let ag = platform == "antigravity";
        let parent = if event == "inject-workflow-state"
            || (event == "session-start" && (platform == "pi" || input["source"] == "compact"))
        {
            dir.and_then(|dir| Parent::read(self.root, task, dir.rsplit('/').next()?))
        } else {
            None
        };
        let keyword = self.config["prompt_injection"]["skip_keyword"]
            .as_str()
            .unwrap_or("no-trellis");
        if event == "inject-workflow-state" {
            let prompt = if ag { "lastUserInput" } else { "prompt" };
            if skip(string(&input[prompt]), keyword) {
                let _ = self.repeated_notice(platform, input, None, None);
                return Ok(None);
            }
            let body = self.breadcrumb(platform, &state, parent.as_ref())?;
            let cacheable = state.get("error").is_none().then_some(body.as_str());
            if self
                .repeated_notice(platform, input, cacheable, parent.as_ref())
                .unwrap_or(false)
            {
                return Ok(None);
            }
            let response = if ag {
                json!({"injectSteps":[{"systemMessage":{"systemMessage":body}}]})
            } else {
                envelope("UserPromptSubmit", &body)
            };
            return Ok(Some(response.to_string()));
        }
        if event == "session-start" {
            let _ = self.repeated_notice(platform, input, None, None);
        }
        if ag {
            if event != "session-start" {
                return Ok(None);
            }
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
            return Ok(Some(
                json!({"injectSteps":[{"systemMessage":{"systemMessage":body}}]}).to_string(),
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
                let mut body = self.session_overview(platform, &state);
                // Compaction can continue the current turn without another prompt event.
                if platform != "pi" && input["source"] == "compact" {
                    let notice = self.breadcrumb(platform, &state, parent.as_ref())?;
                    if state.get("error").is_none() {
                        let _ =
                            self.repeated_notice(platform, input, Some(&notice), parent.as_ref());
                    }
                    body.push('\n');
                    body.push_str(&notice);
                }
                let mut response = envelope("SessionStart", &body);
                if platform == "codex" {
                    response["systemMessage"] = json!(format!(
                        "Trellis context injected ({} chars)",
                        body.chars().count()
                    ))
                } else if platform == "pi" {
                    // Resolve the workflow and task from the same device-local session.
                    response["skipKeyword"] = json!(keyword);
                    response["dispatchMode"] =
                        json!(if self.dispatch(platform).0 == DispatchMode::Inline {
                            "inline"
                        } else {
                            "sub-agent"
                        });
                    response["workflowState"] =
                        json!(self.breadcrumb(platform, &state, parent.as_ref())?);
                    if let Some(info) = parent {
                        response["parentRevision"] = json!(info.revision);
                    }
                    response["taskDir"] = json!(dir.filter(|_| state.get("error").is_none()));
                } else {
                    response["additional_context"] = json!(body)
                }
                response.to_string()
            }
            _ => return Err("Unknown hook event".into()),
        };
        Ok(Some(text))
    }
}
