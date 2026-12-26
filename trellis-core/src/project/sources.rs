//! Fetch into an isolated checkout. Never run a command supplied by a registry.
use super::*;
use std::collections::BTreeSet;

pub(super) const DEFAULT: &str = "gh:mindfold-ai/marketplace";
const SPEC: &str = ".trellis/spec";
pub(super) const CONFIG: &str = ".trellis/config.yaml";
pub(super) const WORKFLOW: &str = ".trellis/workflow.md";

pub struct Sources {
    pub template: Option<String>,
    pub registry: Option<String>,
    pub append: bool,
    pub overwrite: bool,
    pub workflow: Option<String>,
    pub workflow_source: Option<String>,
    pub with_statusline: bool,
}

struct Source {
    url: String,
    sub: String,
    reference: Option<String>,
}

fn registry_git(dir: &Path) -> Command {
    let mut git = Command::new("git");
    // Commands run by a project hook must not resolve HEAD in the caller's checkout.
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ] {
        git.env_remove(key);
    }
    git.current_dir(dir).env("GIT_TERMINAL_PROMPT", "0");
    git
}

impl Source {
    fn parse(input: &str) -> Result<Self> {
        if input.chars().any(char::is_control) || input.contains(['?', '@']) {
            return Err("Invalid registry source; credentials must not be stored".into());
        }
        let (source, revision) = input
            .split_once('#')
            .map_or((input, None), |(s, r)| (s, Some(r.to_owned())));
        let (mut url, mut sub, mut reference) = (String::new(), String::new(), revision);
        if let Some(path) = source.strip_prefix("file://") {
            let p = Path::new(path);
            if !p.is_absolute() || !p.is_dir() {
                return Err("Expected absolute local Git registry directory".into());
            }
            url = path.to_owned();
        } else if source.starts_with("https://") {
            if let Some((repo, tail)) = source
                .split_once("/-/tree/")
                .or_else(|| source.split_once("/tree/"))
            {
                let (branch, path) = tail.split_once('/').unwrap_or((tail, ""));
                reference = Some(branch.into());
                sub = path.into();
                url = repo.into();
            } else {
                url = source.into()
            }
        } else {
            let (prefix, rest) = source.split_once(':').unwrap_or(("gh", source));
            let host = match prefix {
                "gh" | "github" => "github.com",
                "gitlab" => "gitlab.com",
                "bitbucket" => "bitbucket.org",
                _ => return Err("Unsupported registry scheme".into()),
            };
            let mut parts = rest.splitn(3, '/');
            let owner = parts.next().unwrap_or_default();
            let repo = parts.next().unwrap_or_default();
            if [owner, repo].iter().any(|s| {
                s.is_empty()
                    || !s
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                    || matches!(*s, "." | "..")
            }) {
                return Err("Expected owner/repository".into());
            }
            url.push_str(&format!("https://{host}/{owner}/{repo}.git"));
            sub = parts.next().unwrap_or_default().to_owned();
        }
        if reference
            .as_deref()
            .is_some_and(|r| r.is_empty() || r.starts_with('-'))
        {
            return Err("Invalid registry revision".into());
        }
        Ok(Self {
            url,
            sub,
            reference,
        })
    }

    fn checkout(&self) -> Result<(tempfile::TempDir, PathBuf)> {
        let tmp = tempfile::tempdir()?;
        let mut git = registry_git(tmp.path());
        // A relative hooks path could name a directory supplied by the registry.
        let mut hooks = std::ffi::OsString::from("core.hooksPath=");
        hooks.push(tmp.path().join("disabled"));
        git.arg("-c").arg(hooks).args([
            "-c",
            "http.lowSpeedLimit=1",
            "-c",
            "http.lowSpeedTime=30",
            "clone",
            "--depth=1",
            "--no-local",
            "--quiet",
        ]);
        if let Some(branch) = &self.reference {
            git.arg("--branch").arg(branch);
        }
        let output = git.arg("--").arg(&self.url).arg("registry").output()?;
        if !output.status.success() {
            return Err("Could not fetch registry. Check source and revision.".into());
        }
        let mut base = tmp.path().join("registry");
        if !self.sub.is_empty() {
            base = inside(&base, &self.sub)?;
        }
        Ok((tmp, base))
    }

    fn fetch(&self, id: Option<&str>) -> Result<Files> {
        let (_tmp, mut base) = self.checkout()?;
        if let Some(id) = id {
            base = templates(&base, "spec", Some(id))?
                .remove(id)
                .ok_or("Template not found in registry")?;
        } else if inside(&base, "index.json")?.try_exists()? {
            return Err("Registry index requires --template <id>".into());
        }
        let mut files = Files::new();
        collect(&base, "", &mut files, &mut BTreeSet::new())?;
        if files.is_empty() {
            return Err("Empty spec source".into());
        }
        Ok(files)
    }
}

fn templates(base: &Path, kind: &str, id: Option<&str>) -> Result<BTreeMap<String, PathBuf>> {
    let doc: Value = serde_json::from_slice(&fs::read(inside(base, "index.json")?)?)?;
    let mut paths = BTreeMap::new();
    for item in doc["templates"]
        .as_array()
        .ok_or("Missing registry templates")?
        .iter()
        .filter(|t| t["type"] == kind && id.is_none_or(|id| t["id"] == id))
    {
        let key = item["id"].as_str().ok_or("Missing template id")?;
        let path = item["path"].as_str().ok_or("Missing template path")?;
        let file = inside(base, path)?;
        if kind == "workflow" {
            workflow::validate_id(key)?;
            if !path.ends_with(".md") || !file.is_file() || file.metadata()?.len() > 2_000_000 {
                return Err("Expected a Markdown workflow up to 2000000 bytes".into());
            }
        }
        if item["name"].as_str().is_none() || paths.insert(key.to_owned(), file).is_some() {
            return Err("Invalid or ambiguous template entry".into());
        }
    }
    Ok(paths)
}

pub(super) fn list_workflows(source: &str) -> Result<Vec<String>> {
    let (_tmp, base) = Source::parse(source)?.checkout()?;
    Ok(templates(&base, "workflow", None)?.into_keys().collect())
}

pub(super) fn fetch_workflow(source: &str, id: &str) -> Result<(String, String)> {
    let (_tmp, base) = Source::parse(source)?.checkout()?;
    let path = templates(&base, "workflow", Some(id))?
        .remove(id)
        .ok_or("Template not found in registry")?;
    let body = fs::read_to_string(path)?;
    if body.trim().is_empty() || body.contains('\0') {
        return Err("Empty or binary workflow".into());
    }
    let git = registry_git(&base)
        .args(["rev-parse", "--verify", "HEAD^{commit}"])
        .output()?;
    if !git.status.success() {
        return Err("Could not resolve workflow revision".into());
    }
    Ok((body, String::from_utf8(git.stdout)?.trim().to_owned()))
}

fn inside(root: &Path, path: &str) -> Result<PathBuf> {
    if path
        .split('/')
        .any(|s| s.eq_ignore_ascii_case(".git") || s.chars().any(char::is_control))
    {
        return Err("Invalid registry path".into());
    }
    checked(root, path)
}

fn collect(
    base: &Path,
    prefix: &str,
    files: &mut Files,
    seen: &mut BTreeSet<String>,
) -> Result<()> {
    for item in fs::read_dir(base.join(prefix))? {
        let name = item?
            .file_name()
            .into_string()
            .map_err(|_| "Invalid registry path")?;
        if prefix.is_empty() && name == ".git" {
            continue;
        }
        let rel = format!("{prefix}{name}");
        if !seen.insert(rel.nfc().collect::<String>().to_lowercase()) {
            return Err("Ambiguous registry path".into());
        }
        let path = inside(base, &rel)?;
        if path.is_dir() {
            collect(base, &format!("{rel}/"), files, seen)?;
        } else {
            if !path.is_file() || files.len() >= 10000 || path.metadata()?.len() > 8 * 1024 * 1024 {
                return Err("Invalid registry file".into());
            }
            let body = fs::read_to_string(path)?;
            if body.contains('\0') {
                return Err("Binary spec file".into());
            }
            files.insert(format!("{SPEC}/{rel}"), (body, true));
        }
    }
    Ok(())
}

fn config(body: &mut String, source: &str, id: Option<&str>) -> Result<()> {
    let mut spec = json!({"source":source});
    if let Some(id) = id {
        spec["template"] = json!(id);
    }
    let yaml = serde_yaml_ng::to_string(&json!({"registry":{"spec":spec}}))?;
    *body = format!("{}\n\n# Registry\n{yaml}", body.trim_end());
    Ok(())
}

pub(super) fn refresh(files: &mut Files, yaml: &Value) -> Result<bool> {
    if let Some(id) = yaml["workflow_template"]
        .as_str()
        .filter(|s| *s != "native")
    {
        files.remove(WORKFLOW);
        // Updating platform assets must never reselect or relabel a standalone workflow.
        files.remove(WORKFLOW_VERSION);
        custom_workflow(files, id)?;
    }
    let spec = &yaml["registry"]["spec"];
    let Some(source) = spec["source"].as_str() else {
        return Ok(false);
    };
    let id = spec["template"].as_str();
    files.extend(Source::parse(source)?.fetch(id)?);
    config(
        &mut files.get_mut(CONFIG).ok_or("Missing config")?.0,
        source,
        id,
    )?;
    Ok(true)
}

fn custom_workflow(files: &mut Files, id: &str) -> Result<()> {
    let body = &mut files.get_mut(CONFIG).ok_or("Missing config")?.0;
    *body = workflow::select_config(body, id)?;
    Ok(())
}

impl Sources {
    pub(super) fn install(
        &self,
        root: &Path,
        mut files: Files,
        existing: Existing,
        user: Option<&str>,
    ) -> Result<usize> {
        let remote = self.template.is_some() || self.registry.is_some();
        if !remote && (self.append || self.overwrite) {
            return Err("--append and --overwrite require a registry or template".into());
        }
        if self.with_statusline {
            let settings = files
                .get_mut(".claude/settings.json")
                .ok_or("--with-statusline requires Claude")?;
            #[cfg(feature = "legacy-fixtures")]
            let assets: Value = serde_json::from_reader(GzDecoder::new(
                &include_bytes!("../../assets/legacy-update.json.gz")[..],
            ))?;
            #[cfg(feature = "legacy-fixtures")]
            let interpreter = if cfg!(windows) { "python" } else { "python3" };
            #[cfg(not(feature = "legacy-fixtures"))]
            let old = json!({"statusLine":{"type":"command","command":"trellis hook statusline --platform claude"}});
            #[cfg(feature = "legacy-fixtures")]
            let old = json!({"statusLine":{"type":"command","command":format!("{interpreter} .claude/hooks/statusline.py")}});
            settings.0 = update::render(
                ".claude/settings.json",
                &old.to_string(),
                settings.0.clone(),
            )
            .0;
            #[cfg(feature = "legacy-fixtures")]
            files.insert(
                ".claude/hooks/statusline.py".into(),
                (
                    assets["statusline"]
                        .as_str()
                        .ok_or("Missing statusline")?
                        .into(),
                    false,
                ),
            );
        }
        let mut origin = None;
        let current = checked(root, WORKFLOW)?.try_exists()?;
        if self.workflow_source.is_some()
            && self.workflow.as_deref().is_none_or(|id| id == "native")
        {
            return Err("--workflow-source requires a registry workflow".into());
        }
        if current || checked(root, WORKFLOW_VERSION)?.try_exists()? {
            let config = update::read(root, CONFIG)?.unwrap_or_default();
            let yaml: Value = serde_yaml_ng::from_str(&config)?;
            let selected = workflow::selection(&yaml)?;
            let receipt = install::receipt(root)?;
            workflow::validate_selection(
                &yaml,
                &receipt,
                update::read(root, WORKFLOW_VERSION)?.as_deref(),
            )?;
            if self.workflow.as_deref().is_some_and(|id| id != selected)
                || self
                    .workflow_source
                    .as_deref()
                    .is_some_and(|src| receipt["workflow"]["source"] != src)
            {
                return Err(
                    "Workflow already installed. Use trellis workflow --template <id> to switch."
                        .into(),
                );
            }
            if selected != "native" {
                // Adding a host must not reset a project-selected workflow.
                files.remove(WORKFLOW);
                files.remove(WORKFLOW_VERSION);
                custom_workflow(&mut files, selected)?;
            }
        } else if let Some(id) = self.workflow.as_deref().filter(|s| *s != "native") {
            if checked(root, CONFIG)?.try_exists()? {
                return Err("Existing workflow configuration. Finish init and use trellis workflow --template <id>.".into());
            }
            let selected = workflow::variant(id, self.workflow_source.as_deref())?;
            custom_workflow(&mut files, id)?;
            if selected.body.contains(".trellis/scripts/") {
                eprintln!("Warning: this workflow references legacy scripts. Check Rust CLI compatibility.");
            }
            files.insert(WORKFLOW.into(), (selected.body, true));
            files.insert(WORKFLOW_VERSION.into(), (selected.version, true));
            origin = Some(selected.origin);
        }
        let spec = checked(root, SPEC)?;
        let mut replace = false;
        if remote {
            let source = self.registry.as_deref().unwrap_or(DEFAULT);
            files.retain(|key, _| !key.starts_with(".trellis/spec/"));
            let exists = spec.try_exists()?;
            if !exists || self.append || self.overwrite {
                let fetched = Source::parse(source)?.fetch(self.template.as_deref())?;
                for (key, item) in fetched {
                    if !self.append || !checked(root, &key)?.try_exists()? {
                        files.insert(key, item);
                    }
                }
                replace = exists && self.overwrite;
                config(
                    &mut files.get_mut(CONFIG).ok_or("Missing config")?.0,
                    source,
                    self.template.as_deref(),
                )?;
            }
        }
        if !replace {
            return install::apply(root, files, existing, user, false, origin);
        }
        if !spec.is_dir() {
            return Err("Expected spec directory".into());
        }
        let backup = tempfile::Builder::new()
            .prefix(".backup-spec-")
            .tempdir_in(checked(root, ".trellis")?)?
            .keep();
        let original = backup.join("spec");
        fs::rename(&spec, &original)?;
        match install::apply(root, files, existing, user, true, origin) {
            Ok(count) => {
                println!("Original specs: {}", original.display());
                Ok(count)
            }
            Err(err) => {
                if spec.exists() || fs::rename(&original, &spec).is_err() {
                    return Err(format!("{err}. Recover specs from {}", original.display()).into());
                }
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_locations() -> Result<()> {
        for input in [
            "gh:org/repo/sub#dev",
            "https://github.com/org/repo/tree/dev/sub",
        ] {
            let s = Source::parse(input)?;
            assert_eq!(s.sub, "sub");
            assert_eq!(s.reference.as_deref(), Some("dev"));
        }
        assert!(Source::parse("https://user@host/repo").is_err());
        assert!(Source::parse("ext::invalid").is_err());
        Ok(())
    }

    #[test]
    fn local_workflow_revision_is_explicit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = format!("file://{}", dir.path().display());
        let pinned = format!("{source}#v2");
        assert_eq!(Source::parse(&source)?.reference, None);
        assert_eq!(Source::parse(&pinned)?.reference.as_deref(), Some("v2"));
        assert!(Source::parse(&format!("{source}#--local")).is_err());
        assert!(Source::parse(&format!("{source}#")).is_err());
        assert!(Command::new("git")
            .args(["init", "--bare", "-q"])
            .arg(dir.path())
            .status()?
            .success());
        assert!(fetch_workflow(&pinned, "tdd").is_err());
        Ok(())
    }

    #[test]
    fn workflow_index_rejects_ambiguous_or_invalid_entries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("flow.md");
        fs::write(&file, "# Workflow")?;
        let mut entry = json!({"type":"workflow","id":"tdd","name":"TDD","path":"flow.md"});
        let index = |entries: Value| {
            fs::write(
                root.join("index.json"),
                json!({"templates":entries}).to_string(),
            )
        };
        index(json!([entry, entry]))?;
        assert!(templates(root, "workflow", None).is_err());
        assert!(templates(root, "workflow", Some("tdd")).is_err());
        index(json!([entry, {"type":"spec","id":"tdd"}]))?;
        assert_eq!(templates(root, "workflow", None)?["tdd"], file);
        fs::File::create(&file)?.set_len(2_000_001)?;
        assert!(templates(root, "workflow", None).is_err());
        entry["path"] = json!("../outside.md");
        index(json!([entry]))?;
        assert!(templates(root, "workflow", Some("tdd")).is_err());
        Ok(())
    }
}
