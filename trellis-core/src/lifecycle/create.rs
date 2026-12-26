use super::*;

pub struct Create {
    pub title: String,
    pub description: String,
    pub slug: Option<String>,
    pub priority: String,
    pub assignee: Option<String>,
    pub parent: Option<String>,
    pub package: Option<String>,
    pub base_branch: Option<String>,
    pub meta: Vec<String>,
    pub no_start: bool,
    pub force: bool,
}

pub(super) fn slug(title: &str, explicit: Option<String>, prefix: &str) -> Result<String> {
    let s = if let Some(s) = explicit {
        if let Some(rest) = s.strip_prefix(&format!("{prefix}-")) {
            rest.to_owned()
        } else {
            let mut parts = s.splitn(3, '-');
            let date = |v: &str, max: u8| {
                v.len() == 2 && v.parse::<u8>().is_ok_and(|n| (1..=max).contains(&n))
            };
            if date(parts.next().unwrap_or(""), 12)
                && date(parts.next().unwrap_or(""), 31)
                && parts.next().is_some()
            {
                return Err("Pass a slug without a date prefix".into());
            }
            s
        }
    } else {
        title
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };
    component(&s)?;
    if s.contains("..") {
        return Err("Invalid slug".into());
    }
    Ok(s)
}

// A forced replacement discards the old record. Require a recognizable standalone task.
fn replaceable(old: &Value, slug: &str) -> bool {
    old["id"] == slug
        && old["name"] == slug
        && old.get("parent").is_some_and(Value::is_null)
        && old["children"].as_array().is_some_and(Vec::is_empty)
        && ["title", "description", "creator", "assignee"]
            .iter()
            .all(|&key| {
                old[key]
                    .as_str()
                    .is_some_and(|s| !strip_blank(s).is_empty())
            })
        && matches!(
            old["status"].as_str(),
            Some("planning" | "in_progress" | "review" | "completed" | "done" | "dropped")
        )
        && matches!(old["priority"].as_str(), Some("P0" | "P1" | "P2" | "P3"))
        && old["createdAt"]
            .as_str()
            .is_some_and(|s| s.parse::<chrono::NaiveDate>().is_ok())
        && old["meta"].is_object()
        && old["subtasks"].is_array()
        && old["relatedFiles"].is_array()
        && [
            "branch",
            "base_branch",
            "dev_type",
            "scope",
            "package",
            "worktree_path",
            "commit",
            "pr_url",
            "completedAt",
            "notes",
        ]
        .iter()
        .all(|&key| old[key].is_null() || old[key].is_string())
}

impl Store<'_> {
    fn manifests(&self) -> bool {
        [
            ("claude", ".claude"),
            ("codex", ".codex"),
            ("droid", ".factory"),
            ("pi", ".pi"),
        ]
        .iter()
        .any(|(platform, dir)| {
            self.root.join(dir).is_dir() && self.dispatch(platform).0 == DispatchMode::SubAgent
        })
    }

    pub fn create(&self, args: Create) -> Result<String> {
        self.create_task(args, true)
    }

    pub fn create_task(&self, args: Create, run_hooks: bool) -> Result<String> {
        let title = args.title;
        let description = strip_blank(&args.description);
        if strip_blank(&title).is_empty() || description.is_empty() {
            return Err("Title and description are required".into());
        }
        if !matches!(args.priority.as_str(), "P0" | "P1" | "P2" | "P3") {
            return Err(format!(
                "Invalid priority: {} (expected P0, P1, P2, or P3)",
                args.priority
            )
            .into());
        }
        let developer = crate::developer(self.root);
        let owner = args
            .assignee
            .or_else(|| developer.clone())
            .filter(|s| !strip_blank(s).is_empty())
            .ok_or("No developer set")?;
        let creator = developer.as_ref().unwrap_or(&owner);
        let mut meta = json!({});
        for pair in &args.meta {
            let (key, val) = pair
                .split_once('=')
                .filter(|(k, _)| !k.is_empty())
                .ok_or("Expected --meta key=value")?;
            meta[key] = json!(val);
        }
        let package = if let Some(packages) = self.config["packages"]
            .as_object()
            .filter(|m| !m.is_empty())
        {
            if let Some(p) = args.package {
                if !packages.contains_key(&p) {
                    return Err(format!("Unknown package: {p}").into());
                }
                Some(p)
            } else {
                self.config["default_package"]
                    .as_str()
                    .filter(|p| packages.contains_key(*p))
                    .map(str::to_owned)
            }
        } else {
            if args.package.is_some() {
                eprintln!("Warning: --package ignored in single-repo project");
            }
            None
        };
        let now = Local::now();
        let prefix = now.format("%m-%d").to_string();
        let slug = slug(&title, args.slug, &prefix)?;
        let name = format!("{prefix}-{slug}");
        let lock = self.task_lock()?;
        let base = self.root.join(TASKS);
        let dir = base.join(&name);
        let parent = args.parent.map(|s| self.resolve(&s)).transpose()?;
        if parent.as_ref() == Some(&name) {
            return Err("Cannot parent a task to itself".into());
        }
        if let Some(p) = &parent {
            let parent_record = object(&self.record(p))?;
            self.scan_relations(p, &parent_record, true)?;
            if !parent_record["parent"].is_null() {
                return Err("Only root tasks can have children".into());
            }
        }
        let base_branch = args
            .base_branch
            .as_deref()
            .map(strip_blank)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                self.git(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
                    .ok()
                    .and_then(|r| r.strip_prefix("origin/").map(str::to_owned))
            })
            .or_else(|| self.branch())
            .unwrap_or_else(|| "main".into());
        let data = json!({
            "id":slug,"name":slug,"title":title,"description":description,"status":"planning",
            "dev_type":null,"scope":null,"package":package,"priority":args.priority,
            "creator":creator,"assignee":owner,"createdAt":now.format("%Y-%m-%d").to_string(),
            "completedAt":null,"branch":null,"base_branch":base_branch,"worktree_path":null,
            "commit":null,"pr_url":null,"subtasks":[],"children":[],"parent":parent,"relatedFiles":[],
            "notes":"","meta":meta
        });

        let fresh = !dir.try_exists()?;
        if fresh {
            self.check_new_name(&name)?;
            fs::create_dir(&dir)?;
        } else if !args.force || dir.is_symlink() || !dir.is_dir() {
            return Err(format!("Task already exists: {name}").into());
        }
        if !fresh {
            let old = object(&self.record(&name))?;
            self.check_relations(&name, &old)?;
            if !replaceable(&old, &slug) {
                return Err("Cannot force overwrite a linked or invalid task".into());
            }
        }
        let result = (|| -> Result<()> {
            let mut changes = Changes::default();
            changes.save(&self.record(&name), &data)?;
            let prd = dir.join("prd.md");
            if !prd.try_exists()? {
                let body = format!(
                    include_str!("prd.txt"),
                    title = strip_blank(&title),
                    description = description
                );
                changes.replace(&prd, Some(body.as_bytes()))?;
            }
            if self.manifests() {
                for file in ["implement.jsonl", "check.jsonl"] {
                    let path = dir.join(file);
                    if !path.try_exists()? {
                        changes.replace(&path, Some(b""))?;
                    }
                }
            }
            if let Some(p) = parent {
                let path = self.record(&p);
                let mut parent = object(&path)?;
                if parent["children"].is_null() {
                    parent["children"] = json!([]);
                }
                let children = parent["children"]
                    .as_array_mut()
                    .ok_or("Invalid children")?;
                if !children.contains(&json!(name)) {
                    children.push(json!(name));
                }
                changes.save(&path, &parent)?;
            }
            changes.commit();
            Ok(())
        })();
        if fresh && result.is_err() {
            let _ = fs::remove_dir(&dir);
        }
        result?;
        let reference = format!("{TASKS}/{name}");
        if !args.no_start {
            let mut changes = Changes::default();
            match self.activate("create", &reference, &mut changes) {
                Ok(_) => changes.commit(),
                Err(e) => eprintln!("Warning: activation failed: {e}"),
            }
        }
        drop(lock);
        if run_hooks {
            self.hook("after_create", &self.record(&name));
        }
        Ok(reference)
    }
}
