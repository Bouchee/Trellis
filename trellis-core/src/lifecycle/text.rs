use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const BAR: &str = "========================================";
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn packages(info: &Value, full: bool, guides: bool) -> String {
    let layers = items(&info["specLayers"])
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join(", ");
    if info["mode"] == "single-repo" {
        let mut out = if full {
            "Single-repo project (no packages configured)\n"
        } else {
            "## PACKAGES\n(single-repo mode)"
        }
        .to_string();
        if !layers.is_empty() {
            out += &format!("\nSpec layers: {layers}");
        }
        return out;
    }
    let mut out = "## PACKAGES\n".to_owned();
    if full {
        out.push('\n');
    }
    for p in items(&info["packages"]) {
        let name = text(&p["name"]);
        let path = text(&p["path"]);
        let layers = items(&p["specLayers"]).iter().map(text).collect::<Vec<_>>();
        let git = p["isGitRepo"] == true;
        let default = p["default"] == true;
        if !full {
            let _ = write!(out, "- {name:<16} {path:<20}");
            if !layers.is_empty() {
                out += &format!("  [{}]", layers.join(", "));
            }
            if p["isSubmodule"] == true {
                out += "  (submodule)";
            }
            if git {
                out += "  (git repo)";
            }
            if default {
                out += "  *";
            }
            out.push('\n');
            continue;
        }
        out += &format!("### {name}");
        if default {
            out += " (default)";
        }
        if p["type"] != "local" {
            out += &format!(" [{}]", text(&p["type"]));
        }
        if git {
            out += " [git repo]";
        }
        let scope = &info["specScope"];
        let active = info["activeTaskPackage"]
            .as_str()
            .or(info["defaultPackage"].as_str());
        if (scope == "active_task" && active.is_some_and(|s| s != name))
            || (scope.is_array() && !items(scope).contains(&p["name"]))
        {
            out += " (out of scope)";
        }
        out += &format!("\nPath: {path}\n");
        if layers.is_empty() {
            out += "Spec: not configured\n";
        } else {
            out += &format!("Spec layers: {}\n", layers.join(", "));
            for layer in layers {
                out += &format!("  - .trellis/spec/{name}/{layer}/index.md\n");
            }
        }
        out.push('\n');
    }
    if full && guides {
        out += "### Shared Guides (always included)\nPath: .trellis/spec/guides/index.md\n";
    }
    if !full {
        if let Some(name) = info["defaultPackage"].as_str() {
            out += &format!("Default package: {name}");
        } else {
            out.pop();
        }
    }
    out
}

fn git_section(out: &mut String, git: &Value, short: &str) {
    let suffix = if git["name"].is_null() {
        String::new()
    } else {
        format!(" ({}: {})", text(&git["name"]), text(&git["path"]))
    };
    out.push_str(&format!("## GIT STATUS{suffix}\n"));
    if git["isRepo"] == false {
        out.push_str("Root is not a Git repository.\nRun Git commands from the package repository paths listed below.\n\n## RECENT COMMITS\nRoot has no Git commit history because it is not a Git repository.\n\n");
        return;
    }
    out.push_str(&format!(
        "Branch: {}\nWorking directory: ",
        text(&git["branch"])
    ));
    if git["isClean"] == true {
        out.push_str("Clean\n");
    } else {
        out.push_str(&format!(
            "{} uncommitted change(s)\n",
            git["uncommittedChanges"]
        ));
        if suffix.is_empty() {
            out.push_str("\nChanges:\n");
            for s in short.lines().take(10) {
                out.push_str(s);
                out.push('\n');
            }
        }
    }
    out.push_str(&format!("\n## RECENT COMMITS{suffix}\n"));
    let commits = items(&git["recentCommits"]);
    if commits.is_empty() {
        out.push_str("(no commits)\n");
    }
    for c in commits {
        out.push_str(&format!("{} {}\n", text(&c["hash"]), text(&c["message"])));
    }
    out.push('\n');
}

fn name(task: &Value) -> &str {
    text(&task["dir"]).rsplit('/').next().unwrap_or("")
}
fn progress(root: &Path, t: &Value, all: &BTreeMap<&str, &Value>) -> String {
    let children = items(&t["children"]);
    if children.is_empty() {
        return String::new();
    }
    let mut done = 0;
    let mut unresolved = 0;
    for child in children {
        let id = text(child);
        match context::child_done(root, name(t), id, all.get(id).copied()) {
            Some(true) => done += 1,
            Some(false) => (),
            None => unresolved += 1,
        }
    }
    let mut result = format!(" [{done}/{} done]", children.len());
    if unresolved > 0 {
        let _ = write!(result, " [{unresolved} unresolved]");
    }
    result
}

fn tree(root: &Path, out: &mut String, tasks: &[Value], all: &BTreeMap<&str, &Value>) {
    let mut pending = tasks
        .iter()
        .rev()
        .filter(|t| t["parent"].is_null())
        .map(|t| (t, 0usize))
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some((t, depth)) = pending.pop() {
        if !seen.insert(name(t).to_owned()) {
            continue;
        }
        let _ = writeln!(
            out,
            "{}- {}/ ({}){} @{}",
            "  ".repeat(depth),
            name(t),
            text(&t["status"]),
            progress(root, t, all),
            t["assignee"].as_str().unwrap_or("-")
        );
        for child in items(&t["children"]).iter().rev() {
            if let Some(row) = all.get(text(child)) {
                if row["parent"] == name(t) {
                    pending.push((row, depth + 1));
                }
            }
        }
    }
    for task in tasks {
        if seen.insert(name(task).to_owned()) {
            let _ = writeln!(
                out,
                "- {}/ ({}) [unresolved parent]",
                name(task),
                text(&task["status"])
            );
        }
    }
    if seen.is_empty() {
        out.push_str("(no active tasks)\n");
    }
    let _ = writeln!(out, "Total: {} active task(s)\n", seen.len());
}

impl Store<'_> {
    pub fn render_context(&self, mode: &str, data: &Value) -> Result<String> {
        if mode == "packages" {
            return Ok(packages(
                data,
                true,
                self.root.join(".trellis/spec/guides").is_dir(),
            ));
        }
        let record = mode == "record";
        let tag = if record { " (RECORD MODE)" } else { "" };
        let mut out = format!("{BAR}\nSESSION CONTEXT{tag}\n{BAR}\n\n");
        let dev = text(&data["developer"]);
        if !record {
            out += "## DEVELOPER\n";
        }
        if dev.is_empty() {
            out += "ERROR: Not initialized. Run: trellis developer init <name>";
            return Ok(out);
        }
        let tasks = crate::tasks(self.root, None, None)?;
        let all = tasks
            .iter()
            .map(|t| (name(t), t))
            .collect::<BTreeMap<_, _>>();
        let mut mine = String::new();
        for t in tasks.iter().filter(|t| t["assignee"] == dev) {
            let _ = write!(
                mine,
                "- [{}] {} ({}){}",
                text(&t["priority"]),
                text(&t["title"]),
                text(&t["status"]),
                progress(self.root, t, &all)
            );
            if record {
                mine += &format!(" — {}", name(t));
            }
            mine.push('\n');
        }
        if record {
            out+=&format!("## [!!!] MY ACTIVE TASKS (Assigned to {dev})\n[!] Review whether any should be archived before recording this session.\n\n");
            if mine.is_empty() {
                out += "(no active tasks assigned to you)\n";
            } else {
                out += &mine;
            }
            out.push('\n');
        } else {
            out += &format!("Name: {dev}\n\n");
        }
        // Both leading columns of Git short status carry information.
        let changes = Command::new("git")
            .current_dir(self.root)
            .args(["status", "--short"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        git_section(&mut out, &data["git"], &changes);
        for repo in items(&data["packageGit"]) {
            git_section(&mut out, repo, "");
        }
        let (state, task) = self.active_record()?;
        out += "## CURRENT TASK\n";
        if let Some(dir) = state["current_task"]["dir"].as_str() {
            out += &format!("Path: {dir}\nSource: {}\n", text(&state["source"]));
            if !task.is_null() {
                out += &format!(
                    "Name: {}\nStatus: {}\n",
                    task["name"].as_str().unwrap_or(text(&task["id"])),
                    text(&task["status"])
                );
                if let Some(parent) = agent::parent_path(&task) {
                    let _ = writeln!(out, "Parent: {parent}");
                }
                if !record {
                    out += &format!(
                        "Created: {}\n",
                        task["createdAt"].as_str().unwrap_or("unknown")
                    );
                    if !text(&task["description"]).is_empty() {
                        out += &format!("Description: {}\n", text(&task["description"]));
                    }
                }
            }
            if !record && self.root.join(dir).join("prd.md").is_file() {
                out += "\n[!] This task has prd.md - read it for task details\n";
            }
        } else {
            out += "(none)\n";
        }
        if !record {
            out += "\n## ACTIVE TASKS\n";
            tree(self.root, &mut out, &tasks, &all);
            out += "## MY TASKS (Assigned to me)\n";
            if mine.is_empty() {
                out += "(no tasks assigned to you)\n";
            } else {
                out += &mine;
            }
            out += "\n## JOURNAL FILE\n";
            let journal = &data["journal"];
            if text(&journal["file"]).is_empty() {
                out += "No journal file found\n";
            } else {
                out += &format!(
                    "Active file: {}\nLine count: {} / 2000\n",
                    text(&journal["file"]),
                    journal["lines"]
                );
                if journal["nearLimit"] == true {
                    out += "[!] WARNING: Approaching 2000 line limit!\n";
                }
            }
            out+=&format!("\n{}\n\n## PATHS\nWorkspace: .trellis/workspace/{dev}/\nTasks: .trellis/tasks/\nSpec: .trellis/spec/\n",packages(&self.snapshot("packages")?,false,false));
        }
        out += &format!("\n{BAR}");
        Ok(out)
    }
}
