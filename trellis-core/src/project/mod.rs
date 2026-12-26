//! Embedded, versioned project templates. See examples/assets.rs.
mod detect;
mod workflow;
pub use workflow::{WorkflowAction, WorkflowOptions};
mod versions;
pub use versions::check_format;
mod install;
mod sources;
pub use sources::Sources;
mod update;
pub use update::{restore_migration, Preview};

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use unicode_normalization::UnicodeNormalization;

pub const PLATFORMS: [&str; 5] = ["claude", "codex", "droid", "pi", "antigravity"];

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const RECEIPT: &str = ".trellis/.template-hashes.json";
const WORKFLOW_VERSION: &str = ".trellis/.workflow-version";
const VERSION: &str = ".trellis/.version";
const BOOT: &str = ".trellis/tasks/00-bootstrap-guidelines";
type Files = BTreeMap<String, (String, bool)>;

pub struct Bundle(Value);

pub enum Existing {
    Keep,
    Ask,
    Force,
}

pub struct Init<'a> {
    pub user: Option<String>,
    pub existing: Existing,
    pub selected: Vec<&'a str>,
    pub monorepo: Option<bool>,
    pub sources: Sources,
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

pub(crate) fn checked(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', ':', '\0'])
            || part.ends_with(['.', ' '])
        {
            return Err(format!("Invalid project path: {rel}").into());
        }
        path.push(part);
        #[cfg(windows)]
        if let Ok(meta) = fs::symlink_metadata(&path) {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(format!("Refusing reparse point: {rel}").into());
            }
        }
        if path.is_symlink() {
            return Err(format!("Refusing linked path: {rel}").into());
        }
    }
    Ok(path)
}

fn hash(text: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(text.replace("\r\n", "\n").as_bytes())
    )
}

impl Bundle {
    pub fn load() -> Result<Self> {
        #[cfg(feature = "legacy-fixtures")]
        let bytes = include_bytes!("../../assets/legacy-templates.json.gz");
        #[cfg(not(feature = "legacy-fixtures"))]
        let bytes = include_bytes!("../../assets/templates.json.gz");
        let mut bundle: Value = serde_json::from_reader(GzDecoder::new(&bytes[..]))?;
        if !cfg!(feature = "legacy-fixtures") {
            let id = bundle["portable"]["projects"]["fullstack"][VERSION][0]
                .as_u64()
                .ok_or("Missing CLI version slot")? as usize;
            bundle["strings"][id] = json!(env!("CARGO_PKG_VERSION"));
        }
        Ok(Self(bundle))
    }
    fn host(&self) -> &Value {
        &self.0[if !cfg!(feature = "legacy-fixtures") {
            "portable"
        } else if cfg!(windows) {
            "python"
        } else {
            "python3"
        }]
    }
    pub fn platforms(&self) -> Result<Vec<&str>> {
        Ok(self.host()["platforms"]
            .as_object()
            .ok_or("Missing platform registry")?
            .keys()
            .map(String::as_str)
            .collect())
    }
    pub fn configured_platforms(&self, root: &Path) -> Result<Vec<&str>> {
        let receipt = install::receipt(root)?;
        let tracked = &receipt["hashes"];
        let mut configured = Vec::new();
        for name in self.platforms()? {
            let paths = self.host()["platforms"][name]
                .as_object()
                .ok_or("Missing platform templates")?;
            // Shared skills alone do not identify a host.
            if (name == "antigravity" && receipt["antigravity"] == true)
                || paths.keys().any(|path| {
                    !path.starts_with(".agents/")
                        && tracked.get(path).is_some()
                        && root.join(path).is_file()
                })
            {
                configured.push(name);
            }
        }
        Ok(configured)
    }

    fn expand(&self, entries: &Value) -> Result<Files> {
        let mut files = Files::new();
        for (path, item) in entries.as_object().ok_or("Unknown template set")? {
            let id = item[0].as_u64().ok_or("Invalid resource id")? as usize;
            let text = self.0["strings"][id]
                .as_str()
                .ok_or("Missing template body")?;
            files.insert(path.clone(), (text.to_owned(), item[1] == true));
        }
        Ok(files)
    }

    fn project(&self, root: &Path, mode: Option<bool>) -> Result<Files> {
        let types = &self.host()["projects"];
        let mut files = self.expand(&types[self.kind(root)])?;
        let packages = self.packages(root, mode)?;
        if packages.is_empty() {
            return Ok(files);
        }
        let mut config = String::from("\n\n# Auto-detected monorepo packages\npackages:\n");
        let mut sections = String::new();
        let mut checklist = String::new();
        let mut related = vec![];
        let specs = self.expand(&types["fullstack"])?;
        files.retain(|k, _| {
            !k.starts_with(".trellis/spec/") || k.starts_with(".trellis/spec/guides/")
        });
        for p in &packages {
            let name = &p.name;
            let path = &p.path;
            if path.contains(['#', '\n', '\r']) {
                return Err("Unsupported YAML package path".into());
            }
            config += &format!("  {name}:\n    path: {path}\n");
            if p.submodule {
                config += "    type: submodule\n";
            } else if p.git {
                config += "    git: true\n";
            }
            related.push(format!(".trellis/spec/{name}/"));
            checklist += &format!("- [ ] Fill guidelines for {name}\n");
            sections += &format!("\n### Package: {name} (\x60spec/{name}/\x60)\n");
            for layer in ["backend", "frontend"] {
                if p.kind != layer && p.kind != "fullstack" {
                    continue;
                }
                let label = if layer == "backend" {
                    "Backend"
                } else {
                    "Frontend"
                };
                sections +=
                    &format!("\n- {label} guidelines: \x60.trellis/spec/{name}/{layer}/\x60\n");
                for (key, value) in &specs {
                    if key.starts_with(&format!(".trellis/spec/{layer}/")) {
                        files.insert(
                            key.replacen("spec/", &format!("spec/{name}/"), 1),
                            value.clone(),
                        );
                    }
                }
            }
        }
        let default = packages
            .iter()
            .find(|p| !p.submodule)
            .unwrap_or(&packages[0]);
        config += &format!("default_package: {}\n", default.name);
        let yaml = &mut files
            .get_mut(".trellis/config.yaml")
            .ok_or("Missing config")?
            .0;
        *yaml = yaml.trim_end().to_owned() + &config;
        let _: Value = serde_yaml_ng::from_str(yaml)?;
        let prd = &mut files
            .get_mut(&format!("{BOOT}/prd.md"))
            .ok_or("Missing PRD")?
            .0;
        let start = prd.find("- [ ] Fill ").ok_or("Missing checklist")?;
        let end = prd
            .find("- [ ] Add code examples")
            .ok_or("Missing checklist end")?;
        prd.replace_range(start..end, &checklist);
        let title = "## Spec files to populate\n";
        let start = prd.find(title).ok_or("Missing spec heading")? + title.len();
        let end = prd
            .find("\n\n### Thinking guides")
            .ok_or("Missing spec footer")?;
        prd.replace_range(start..end, &sections);
        let task = &mut files
            .get_mut(&format!("{BOOT}/task.json"))
            .ok_or("Missing bootstrap task")?
            .0;
        let mut data: Value = serde_json::from_str(task)?;
        data["relatedFiles"] = json!(related);
        *task = serde_json::to_string_pretty(&data)?;
        Ok(files)
    }

    fn merge_platforms(&self, files: &mut Files, selected: &[&str]) -> Result<()> {
        for key in selected {
            for (path, entry) in self.expand(&self.host()["platforms"][key])? {
                if let Some(old) = files.insert(path.clone(), entry.clone()) {
                    if old != entry {
                        return Err(format!("Conflicting platform files: {path}").into());
                    }
                }
            }
        }
        Ok(())
    }

    fn onboarding(&self, root: &Path, files: &mut Files, user: Option<&str>) -> Result<()> {
        let tasks = checked(root, ".trellis/tasks")?;
        let empty = !tasks.try_exists()? || fs::read_dir(tasks)?.next().is_none();
        if !empty || user.is_none() {
            files.retain(|path, _| !path.starts_with(BOOT));
        }
        let Some(user) = user else { return Ok(()) };
        if user.is_empty()
            || user.starts_with('-')
            || user.chars().any(char::is_control)
            || user.contains(['*', '?', '<', '>', '"', '|'])
        {
            return Err("Invalid developer name".into());
        }
        checked(root, &format!(".trellis/workspace/{user}"))?;
        if user.contains('/') {
            return Err("Invalid developer name".into());
        }
        let slug = user
            .to_lowercase()
            .nfkd()
            .collect::<String>()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let slug = if slug.is_empty() { "user" } else { &slug };
        let join = format!("00-join-{slug}");
        if !empty
            && !checked(&crate::state::initial(root)?, ".developer")?.exists()
            && !checked(root, &format!(".trellis/tasks/{join}"))?.exists()
        {
            for (path, entry) in self.expand(&self.host()["projects"]["join"])? {
                files.insert(path.replace("00-join-trellisfixture", &join), entry);
            }
        }
        for (path, (body, _)) in files
            .iter_mut()
            .filter(|(k, _)| k.starts_with(".trellis/tasks/"))
        {
            if path.ends_with("task.json") {
                let mut data: Value = serde_json::from_str(body)?;
                for key in ["id", "name", "title", "creator", "assignee"] {
                    if let Some(s) = data[key].as_str() {
                        data[key] = json!(s
                            .replace("00-join-trellisfixture", &join)
                            .replace("trellisfixture", user));
                    }
                }
                data["createdAt"] = json!(chrono::Utc::now().format("%Y-%m-%d").to_string());
                *body = serde_json::to_string_pretty(&data)?;
            } else {
                *body = body
                    .replace("00-join-trellisfixture", &join)
                    .replace("trellisfixture", user);
            }
        }
        Ok(())
    }

    pub fn init(&self, root: &Path, options: Init<'_>) -> Result<usize> {
        check_format(root)?;
        if !cfg!(feature = "legacy-fixtures")
            && checked(root, ".trellis/scripts/task.py")?.is_file()
        {
            return Err("Legacy workspace detected. Preview migration with trellis update --dry-run before changing templates.".into());
        }
        let mut files = self.project(root, options.monorepo)?;
        let selected = if options.selected.is_empty() {
            strings(&self.0["defaults"]).collect()
        } else {
            options.selected
        };
        self.merge_platforms(&mut files, &selected)?;
        let user = options.user.or_else(|| {
            if !root.join(".git").exists() {
                return None;
            }
            let output = Command::new("git")
                .args(["config", "user.name"])
                .current_dir(root)
                .output()
                .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        });
        let user = user.map(|s| s.trim().to_owned());
        self.onboarding(root, &mut files, user.as_deref())?;
        options
            .sources
            .install(root, files, options.existing, user.as_deref())
    }
}
