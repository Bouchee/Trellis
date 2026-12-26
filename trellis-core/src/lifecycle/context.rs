use super::*;
use serde_yaml_ng::Value as Yaml;

// Archived children are absent from the active list. A missing record alone proves nothing.
pub(super) fn archived_child(root: &Path, parent: &str, child: &str) -> Result<Option<String>> {
    component(child)?;
    let archive = root.join(TASKS).join("archive");
    if archive.is_symlink() {
        return Err("Linked archive directory".into());
    }
    if !archive.try_exists()? {
        return Ok(None);
    }
    let mut found = None;
    for month in fs::read_dir(archive)? {
        let month = month?;
        if !month.file_type()?.is_dir() {
            continue;
        }
        let path = month.path().join(child);
        if path.is_symlink() {
            return Err(format!("Linked archived task: {child}").into());
        }
        if !path.try_exists()? {
            continue;
        }
        let data = object(&path.join("task.json"))?;
        if found.is_some() || data["parent"] != parent || data["status"] != "completed" {
            return Err(format!("Conflicting archived child: {child}").into());
        }
        let month = month
            .file_name()
            .into_string()
            .map_err(|_| "Invalid archive path")?;
        component(&month)?;
        found = Some(format!("{TASKS}/archive/{month}/{child}"));
    }
    Ok(found)
}

pub(super) fn child_done(
    root: &Path,
    parent: &str,
    id: &str,
    task: Option<&Value>,
) -> Option<bool> {
    match task {
        Some(t) if t["parent"] == parent && id != parent => {
            Some(matches!(t["status"].as_str(), Some("done" | "completed")))
        }
        None if matches!(archived_child(root, parent, id), Ok(Some(_))) => Some(true),
        _ => None,
    }
}

fn git_info(path: &Path) -> Value {
    let run = |args: &[&str]| {
        Command::new("git")
            .current_dir(path)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let repo = run(&["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true");
    let mut result = json!({"isRepo":repo,"branch":"","isClean":false,"uncommittedChanges":0,"recentCommits":[]});
    if repo {
        let branch = run(&["branch", "--show-current"])
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let status = run(&["status", "--porcelain"]);
        let changes = status.as_deref().unwrap_or_default().lines().count();
        let commits: Vec<_> = run(&["log", "--oneline", "-5"])
            .unwrap_or_default()
            .lines()
            .map(|s| {
                let (hash, message) = s.split_once(' ').unwrap_or((s, ""));
                json!({"hash":hash,"message":message})
            })
            .collect();
        result = json!({"isRepo":true,"branch":branch,"isClean":status.is_some() && changes==0,
            "uncommittedChanges":changes,"recentCommits":commits});
    }
    result
}

fn layers(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && e.file_name() != "guides")
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

impl Store<'_> {
    pub(super) fn active_record(&self) -> Result<(Value, Value)> {
        let state = self.current()?;
        let record = match state["current_task"]["dir"].as_str() {
            Some(path) if state["error"].is_null() => {
                object(&self.root.join(path).join("task.json"))?
            }
            _ => Value::Null,
        };
        Ok((state, record))
    }

    fn packages(&self, active: &Value) -> Result<Value> {
        let path = self.root.join(".trellis/config.yaml");
        let spec = self.root.join(".trellis/spec");
        let mut packages = vec![];
        // Keep YAML declaration order, including a non-alphabetical default package.
        if path.is_file() && !path.is_symlink() {
            if let Some(yaml) = fs::read(path)
                .ok()
                .and_then(|bytes| serde_yaml_ng::from_slice::<Yaml>(&bytes).ok())
            {
                if let Some(map) = yaml["packages"].as_mapping() {
                    for (name, cfg) in map {
                        let name = name.as_str().ok_or("Invalid package name")?;
                        component(name)?;
                        let kind = cfg["type"].as_str().unwrap_or("local");
                        let path = cfg["path"].as_str().or(cfg.as_str()).unwrap_or(name);
                        packages.push(json!({"name":name,"path":path,"type":kind,"default":self.config["default_package"]==name,
                            "specLayers":layers(&spec.join(name)),"isSubmodule":kind=="submodule","isGitRepo":cfg["git"].as_bool().unwrap_or(false)}));
                    }
                }
            }
        }
        if packages.is_empty() {
            return Ok(json!({"mode":"single-repo","specLayers":layers(&spec)}));
        }
        Ok(
            json!({"mode":"monorepo","packages":packages,"defaultPackage":self.config["default_package"],
            "specScope":self.config["session"]["spec_scope"],"activeTaskPackage":active["package"]}),
        )
    }

    pub fn snapshot(&self, mode: &str) -> Result<Value> {
        let (state, active) = self.active_record()?;
        let packages = self.packages(&active)?;
        if mode == "packages" {
            return Ok(packages);
        }
        let dev = crate::developer(self.root).unwrap_or_default();
        let mut result = json!({"developer":dev,"git":git_info(self.root)});
        let mut repos = vec![];
        if let Some(list) = packages["packages"].as_array() {
            for p in list.iter().filter(|p| p["isGitRepo"] == true) {
                let dir = self.root.join(p["path"].as_str().unwrap_or_default());
                if !dir.join(".git").exists() {
                    continue;
                }
                let mut info = git_info(&dir);
                if let Some(map) = info.as_object_mut() {
                    map.remove("isRepo");
                }
                info["name"] = p["name"].clone();
                info["path"] = p["path"].clone();
                repos.push(info);
            }
        }
        if !repos.is_empty() {
            result["packageGit"] = json!(repos);
        }
        let records = crate::tasks(self.root, None, None)?;
        let mut rows = vec![];
        for t in &records {
            let Some(path) = t["dir"].as_str() else {
                continue;
            };
            let dir = path.rsplit('/').next().unwrap_or(path);
            let raw = object(&self.record(dir))?;
            if mode == "record" {
                if t["assignee"] != dev {
                    continue;
                }
                let done = t["children"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|id| {
                        let Some(id) = id.as_str() else { return false };
                        let child = records.iter().find(|t| {
                            t["dir"].as_str().and_then(|s| s.rsplit('/').next()) == Some(id)
                        });
                        child_done(self.root, dir, id, child) == Some(true)
                    })
                    .count();
                rows.push(json!({"dir":dir,"title":t["title"],"status":t["status"],"priority":t["priority"],
                    "children":t["children"],"childrenDone":done,"parent":t["parent"],"meta":raw.get("meta").cloned().unwrap_or(json!({}))}));
            } else {
                rows.push(json!({"dir":dir,"name":raw["name"].as_str().or(t["id"].as_str()),"status":t["status"],
                    "children":t["children"],"parent":t["parent"]}));
            }
        }
        if mode == "record" {
            result["myTasks"] = json!(rows);
            result["currentTask"] = if active.is_null() {
                Value::Null
            } else {
                let source = state["source"].as_str().unwrap_or_default();
                let (kind, id) = source.split_once(':').unwrap_or((source, ""));
                json!({"path":state["current_task"]["dir"],"name":active["name"].as_str().or(active["id"].as_str()),
                "status":active["status"],"source":kind,"contextKey":id})
            };
        } else {
            result["tasks"] = json!({"active":rows,"directory":TASKS});
            let mut file = String::new();
            let mut lines = 0;
            if !dev.is_empty() {
                component(&dev)?;
                let dir = self.root.join(".trellis/workspace").join(&dev);
                if let Some((_, path)) = journal_files(&dir)?.last_key_value() {
                    file = format!(
                        ".trellis/workspace/{dev}/{}",
                        path.file_name().unwrap().to_string_lossy()
                    );
                    lines = fs::read_to_string(path)?.lines().count();
                }
            }
            result["journal"] = json!({"file":file,"lines":lines,"nearLimit":lines>1800});
        }
        Ok(result)
    }
}

pub(super) fn journal_files(dir: &Path) -> Result<std::collections::BTreeMap<u32, PathBuf>> {
    let mut files = std::collections::BTreeMap::new();
    if dir.is_dir() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            if let Some(n) = entry.file_name().to_str().and_then(|s| {
                s.strip_prefix("journal-")?
                    .strip_suffix(".md")?
                    .parse::<u32>()
                    .ok()
            }) {
                files.insert(n, entry.path());
            }
        }
    }
    Ok(files)
}
