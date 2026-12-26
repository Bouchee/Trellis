//! Optional, explicitly configured Linearis bridge for project hooks.
use super::*;
use crate::project::checked;

fn invoke(args: &[&str]) -> Result<Value> {
    let output = Command::new("linearis").arg("issues").args(args).output()?;
    if !output.status.success() {
        return Err(format!("linearis failed: {}", output.status).into());
    }
    if output.stdout.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

impl Store<'_> {
    pub fn linear(&self, event: &str, path: &Path) -> Result<()> {
        let rel = path
            .strip_prefix(self.root)
            .unwrap_or(path)
            .to_str()
            .ok_or("Invalid task path")?
            .replace('\\', "/");
        if !rel.starts_with(".trellis/tasks/") || !rel.ends_with("/task.json") {
            return Err("Expected a task record".into());
        }
        let path = manage::checked_material(self.root, &rel)?;
        let task = object(&path)?;
        let issue = task["meta"]["linear_issue"].as_str();
        if event == "create" {
            if issue.is_some() {
                return Ok(());
            }
            let config = object(&checked(self.root, ".trellis/hooks.local.json")?)?;
            let cfg = &config["linear"];
            let team = cfg["team"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing linear.team")?;
            let title = task["title"].as_str().ok_or("Missing task title")?;
            let mut args = vec!["create", title, "--team", team];
            if let Some(priority) = match task["priority"].as_str() {
                Some("P0") => Some("1"),
                Some("P1") => Some("2"),
                Some("P2") => Some("3"),
                Some("P3") => Some("4"),
                _ => None,
            } {
                args.extend(["-p", priority]);
            }
            if let Some(project) = cfg["project"].as_str().filter(|p| !p.is_empty()) {
                args.extend(["--project", project])
            }
            if let Some(user) = task["assignee"]
                .as_str()
                .and_then(|a| cfg["assignees"][a].as_str())
            {
                args.extend(["--assignee", user])
            }
            let parent = if let Some(name) = task["parent"].as_str() {
                component(name)?;
                object(&manage::checked_material(
                    self.root,
                    &format!("{TASKS}/{name}/task.json"),
                )?)?
            } else {
                Value::Null
            };
            if let Some(id) = parent["meta"]["linear_issue"].as_str() {
                args.extend(["--parent-ticket", id])
            }
            let result = invoke(&args)?;
            let id = result["identifier"]
                .as_str()
                .ok_or("Missing issue identifier")?;
            let merge = || -> Result<()> {
                let _lock = self.task_lock()?;
                let path = manage::checked_material(self.root, &rel)?;
                let mut latest = object(&path)?;
                if task["id"].as_str().is_none()
                    || ["id", "name", "createdAt", "title", "parent"]
                        .iter()
                        .any(|&k| latest[k] != task[k])
                    || !latest["meta"]["linear_issue"].is_null()
                {
                    return Err("Task identity or Linear issue changed".into());
                }
                let mut changes = Changes::default();
                if latest["meta"].is_null() {
                    latest["meta"] = json!({})
                }
                latest["meta"]
                    .as_object_mut()
                    .ok_or("Invalid metadata")?
                    .insert("linear_issue".into(), json!(id));
                changes.save(&path, &latest)?;
                changes.commit();
                Ok(())
            };
            merge().map_err(|e| {
                format!("Created Linear issue {id}, but failed to attach it: {e}. Check the task before retrying.")
            })?;
            println!("Created Linear issue: {id}");
        } else if let Some(id) = issue {
            if event == "start" || event == "archive" {
                let status = if event == "start" {
                    "In Progress"
                } else {
                    "Done"
                };
                invoke(&["update", id, "-s", status])?;
            }
            if event == "start" || event == "sync" {
                let prd = manage::checked_material(
                    self.root,
                    &format!("{}/prd.md", rel.trim_end_matches("/task.json")),
                )?;
                invoke(&["update", id, "-d", fs::read_to_string(prd)?.trim()])?;
            }
        } else if event == "sync" {
            return Err("Run linear create first".into());
        }
        Ok(())
    }
}
