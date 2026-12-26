//! Read-only planning. Neither installation nor migration writers run here.
use super::*;
mod cleanup;
mod transaction;
use std::collections::BTreeSet;
pub use transaction::restore_migration;

pub(super) fn lock(root: &Path) -> Result<tempfile::NamedTempFile> {
    let path = checked(root, ".trellis/.update.lock")?;
    Ok(tempfile::Builder::new()
        .prefix(".update.lock")
        .rand_bytes(0)
        .tempfile_in(checked(root, ".trellis")?)
        .map_err(|e| format!("Cannot acquire {}: {e}", path.display()))?)
}

pub struct Preview {
    pub no_backup: bool,
    pub force: bool,
    pub skip_all: bool,
    pub create_new: bool,
    pub migrate: bool,
    pub allow_downgrade: bool,
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Part {
    Number(u64),
    Text(String),
}

fn version(s: &str) -> (Vec<u64>, bool, Vec<Part>) {
    let (base, pre) = s.split_once('-').unwrap_or((s, ""));
    let mut nums: Vec<_> = base.split('.').map(|n| n.parse().unwrap_or(0)).collect();
    while nums.last() == Some(&0) {
        nums.pop();
    }
    let parts = pre
        .split('.')
        .map(|p| match p.parse::<u64>() {
            Ok(n) if n.to_string() == p => Part::Number(n),
            _ => Part::Text(p.into()),
        })
        .collect();
    (nums, pre.is_empty(), parts)
}

pub(super) fn read(root: &Path, path: &str) -> Result<Option<String>> {
    let file = checked(root, path)?;
    if !file.try_exists()? {
        return Ok(None);
    }
    if !file.is_file() {
        return Err(format!("Expected regular file: {path}").into());
    }
    Ok(Some(fs::read_to_string(file)?))
}

fn under(path: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('/');
    path == dir
        || path
            .strip_prefix(dir)
            .is_some_and(|tail| tail.starts_with('/'))
}

fn protected(path: &str) -> bool {
    [
        "workspace",
        "tasks",
        "spec",
        ".developer",
        ".current-task",
        ".runtime",
    ]
    .iter()
    .any(|name| under(path, &format!(".trellis/{name}")))
}

pub(super) fn render(path: &str, current: &str, mut target: String) -> (String, bool) {
    if path == ".claude/settings.json" {
        if let (Ok(local), Ok(fresh)) = (
            serde_json::from_str::<Value>(current),
            serde_json::from_str::<Value>(&target),
        ) {
            if let Some(status) = local
                .get("statusLine")
                .filter(|_| fresh.get("statusLine").is_none())
            {
                if let Some(base) = target.trim_end().strip_suffix('}') {
                    let mut status = status.clone();
                    if !cfg!(feature = "legacy-fixtures")
                        && matches!(
                            status["command"].as_str(),
                            Some(
                                "python .claude/hooks/statusline.py"
                                    | "python3 .claude/hooks/statusline.py"
                            )
                        )
                    {
                        status["command"] = json!("trellis hook statusline --platform claude");
                    }
                    let pretty = serde_json::to_string_pretty(&status)
                        .unwrap_or_default()
                        .replace('\n', "\n  ");
                    target = format!("{},\n  \"statusLine\": {pretty}\n}}\n", base.trim_end());
                }
            }
        }
    }
    if path == "AGENTS.md" {
        let start = "<!-- TRELLIS:START -->";
        let end = "<!-- TRELLIS:END -->";
        if let Some((before, rest)) = current.split_once(start) {
            if let Some((body, after)) = rest.split_once(end) {
                let legacy = hash(&format!("{start}{body}{end}"))
                    == "c1f511b1cfc1902f2147da159f09cc51f380b0c9e341cdb3ac5dea5233f3e307";
                return (format!("{before}{}{after}", target.trim()), legacy);
            }
        }
        return (
            format!("{}\n\n{}\n", current.trim_end(), target.trim()),
            false,
        );
    }
    if path.starts_with(".codex/agents/trellis-") && path.ends_with(".toml") {
        if let Ok(doc) = toml::from_str::<Value>(current) {
            let mut insert = String::new();
            for key in ["model", "model_reasoning_effort"] {
                if let Some(s) = doc[key].as_str().filter(|s| !s.is_empty()) {
                    insert += &format!("{key} = {}\n", json!(s));
                }
            }
            if let Some(at) = target
                .find("sandbox_mode =")
                .and_then(|i| target[i..].find('\n').map(|j| i + j + 1))
            {
                target.insert_str(at, &insert);
            }
        }
    }
    (target, false)
}

struct Change {
    path: String,
    previous: Option<String>,
    desired: String,
    category: &'static str,
    action: &'static str,
}

struct Migration {
    source: String,
    target: Option<String>,
    digest: String,
    existing: Option<String>,
}
struct Plan {
    moves: Vec<Migration>,
    blocked: Vec<String>,
    changes: Vec<Change>,
    migrations: BTreeSet<String>,
    skipped: Vec<String>,
    cleanup_dirs: Vec<String>,
    repairs: usize,
}

impl Plan {
    fn replaceable(&self, root: &Path, dir: &str, hashes: &Value) -> Result<bool> {
        if protected(dir) || !checked(root, dir)?.is_dir() {
            return Ok(false);
        }
        for entry in fs::read_dir(checked(root, dir)?)? {
            let name = entry?
                .file_name()
                .into_string()
                .map_err(|_| "Invalid migration path")?;
            let path = format!("{dir}/{name}");
            if checked(root, &path)?.is_dir() {
                if !self.replaceable(root, &path, hashes)? {
                    return Ok(false);
                }
            } else if !self
                .changes
                .iter()
                .any(|c| c.path == path && c.category == "unchanged")
            {
                let Some(saved) = hashes[&path].as_str() else {
                    return Ok(false);
                };
                if read(root, &path)?.is_none_or(|s| hash(&s) != saved) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn report(&self, from: &str, to: &str) -> String {
        let mut lines = vec![format!("Dry run: {from} -> {to}")];
        let mut unchanged = 0;
        for item in &self.changes {
            if item.category == "unchanged" {
                unchanged += 1;
                continue;
            }
            lines.push(format!("{} {} [{}]", item.category, item.path, item.action));
        }
        for path in &self.skipped {
            lines.push(format!("skip {path} [update.skip]"));
        }
        lines.extend(self.migrations.iter().cloned());
        let mut counts = BTreeMap::new();
        for item in &self.changes {
            *counts.entry(item.category).or_insert(0usize) += 1;
        }
        lines.push(format!(
            "{} new, {} auto, {} modified, {} deleted, {} skipped, {} migration entries.",
            counts.get("new").unwrap_or(&0),
            counts.get("auto").unwrap_or(&0),
            counts.get("modified").unwrap_or(&0),
            counts.get("deleted").unwrap_or(&0),
            self.skipped.len(),
            self.migrations.len()
        ));
        if unchanged == self.changes.len() && self.migrations.is_empty() && from == to {
            lines.push("Already up to date!".into());
        }
        lines.push(format!(
            "{unchanged} unchanged, {} hash repairs pending. No files written.",
            self.repairs
        ));
        lines.join("\n")
    }
}

impl Preview {
    fn decision(&self, migration: bool) -> &'static str {
        if self.force {
            "overwrite"
        } else if self.skip_all {
            "skip"
        } else if self.create_new && !migration {
            "create .new"
        } else {
            "confirm"
        }
    }
}

impl Bundle {
    fn configured(
        &self,
        root: &Path,
        assets: &Value,
        hashes: &Value,
        antigravity: bool,
    ) -> Result<Files> {
        let host = &assets[if !cfg!(feature = "legacy-fixtures") {
            "platforms"
        } else if cfg!(windows) {
            "python"
        } else {
            "python3"
        }];
        let mut files = self.expand(&self.host()["projects"]["fullstack"])?;
        let common: BTreeSet<_> = strings(&assets["common"]).collect();
        files.retain(|p, _| common.contains(p.as_str()));
        if files.len() != common.len() {
            return Err("Incomplete update bundle".into());
        }
        let entries = hashes.as_object().ok_or("Invalid hashes")?;
        for name in self.platforms()? {
            let dir = assets["dirs"][name]
                .as_str()
                .ok_or("Missing platform directory")?;
            let paths = host[name].as_object().ok_or("Missing update templates")?;
            if (name == "antigravity" && antigravity)
                || paths
                    .keys()
                    .any(|k| under(k, dir) && entries.contains_key(k))
            {
                files.extend(self.expand(&host[name])?);
            }
        }
        if !checked(root, ".codex")?.try_exists()?
            && ["continue", "finish-work"].iter().any(|id| {
                let key = format!(".agents/skills/trellis-{id}/SKILL.md");
                entries.contains_key(&key) && !files.contains_key(&key)
            })
        {
            files.extend(self.expand(&host["codex"])?);
        }
        Ok(files)
    }

    fn plan_native_migration(&self, root: &Path, plan: &mut Plan, receipt: &Value) -> Result<()> {
        // The original receipt is authoritative for hooks outside .trellis.
        let receipts = &receipt["hashes"];
        if receipt["__version"] != 2 || !receipts.is_object() {
            return Err("Migration requires a valid v2 template receipt".into());
        }
        if !plan.skipped.is_empty() {
            plan.blocked
                .push("review update.skip before migration".into());
        }
        for change in &plan.changes {
            if change.desired.contains(".trellis/scripts/")
                || change.desired.contains("/hooks/statusline.py")
                || change.category == "modified"
                || change.category == "deleted"
            {
                plan.blocked.push(change.path.clone());
            }
        }
        for (key, allowed) in self.0["legacyScripts"]
            .as_object()
            .ok_or("Missing legacy fingerprints")?
        {
            let path = checked(root, key)?;
            if !path.try_exists()? {
                continue;
            }
            if !path.is_file() || path.metadata()?.len() > 4194304 {
                plan.blocked.push(key.clone());
                continue;
            }
            let body = fs::read(&path)?;
            let sum = std::str::from_utf8(&body).ok().map(hash);
            if sum
                .as_deref()
                .is_some_and(|s| receipts[key] == s && strings(allowed).any(|h| h == s))
            {
                plan.moves.push(Migration {
                    source: key.clone(),
                    target: None,
                    digest: format!("file:{:x}", Sha256::digest(&body)),
                    existing: None,
                });
                plan.migrations.insert(format!("retire {key} [back up]"));
            } else {
                plan.blocked.push(key.clone());
                plan.migrations
                    .insert(format!("preserve {key} [modified or unconfirmed]"));
            }
        }
        plan.blocked.sort();
        plan.blocked.dedup();
        Ok(())
    }

    pub fn update(mut self, root: &Path, opts: Preview, dry_run: bool) -> Result<String> {
        #[cfg(feature = "legacy-fixtures")]
        let bytes = include_bytes!("../../assets/legacy-update.json.gz");
        #[cfg(not(feature = "legacy-fixtures"))]
        let bytes = include_bytes!("../../assets/update.json.gz");
        let legacy = !cfg!(feature = "legacy-fixtures")
            && checked(root, ".trellis/scripts/task.py")?.is_file();
        if legacy && checked(root, ".trellis/.format-version")?.try_exists()? {
            return Err(
                "Mixed native and legacy workspace; inspect task.py before migration".into(),
            );
        }
        if legacy && !dry_run && !opts.migrate {
            return Err(
                "Legacy workspace requires migration. Preview with update --migrate --dry-run."
                    .into(),
            );
        }
        if legacy && (opts.force || opts.create_new || opts.skip_all || opts.allow_downgrade) {
            return Err(
                "Legacy migration requires conflict-free input. Use --migrate --dry-run first."
                    .into(),
            );
        }
        let assets: Value = serde_json::from_reader(GzDecoder::new(&bytes[..]))?;
        self.0["strings"]
            .as_array_mut()
            .ok_or("Missing strings")?
            .extend(
                assets["extra"]
                    .as_array()
                    .ok_or("Missing update strings")?
                    .iter()
                    .cloned(),
            );
        check_format(root)?;
        let installed = read(root, VERSION)?;
        let from = installed.as_deref().unwrap_or("unknown");
        let from = from.trim();
        let to = self.0["strings"][self.host()["projects"]["fullstack"][VERSION][0]
            .as_u64()
            .ok_or("Missing version")? as usize]
            .as_str()
            .ok_or("Missing workspace version")?
            .trim();
        let raw_receipt = read(root, RECEIPT)?;
        let receipt = raw_receipt
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .unwrap_or_default();
        // Early template counters predate the native workflow marker.
        let old_counter = !cfg!(feature = "legacy-fixtures")
            && from.starts_with("0.")
            && receipt["__version"] == 2
            && receipt["hashes"].is_object()
            && receipt["hashes"].get(WORKFLOW_VERSION).is_none()
            && !checked(root, WORKFLOW_VERSION)?.try_exists()?
            && read(root, ".trellis/.format-version")?
                .is_some_and(|s| receipt["hashes"][".trellis/.format-version"] == hash(&s));
        if legacy || old_counter {
            let limit = semver::Version::new(0, 6, 17);
            if !semver::Version::parse(from).is_ok_and(|v| v.cmp_precedence(&limit).is_le()) {
                return Err(format!("Legacy migration requires a valid workspace version <= {limit}, found {from:?}. No files written.").into());
            }
        } else if opts.migrate && !cfg!(feature = "legacy-fixtures") {
            return Err("No legacy workspace to migrate. Use trellis update without --migrate for native workspaces.".into());
        }
        if version(from) > version(to) && !opts.allow_downgrade {
            return Ok(format!(
                "Downgrade {from} -> {to} blocked. Use --allow-downgrade. No files written."
            ));
        }
        let mut hashes = json!({});
        if receipt["__version"] == 2 {
            if let Some(entries) = receipt["hashes"].as_object() {
                for (key, digest) in entries {
                    if digest.is_string() && !protected(key) {
                        hashes[key.replace('\\', "/")] = digest.clone();
                    }
                }
            }
        }
        let mut files = self.configured(root, &assets, &hashes, receipt["antigravity"] == true)?;
        let config = read(root, ".trellis/config.yaml")?.unwrap_or_default();
        let yaml: Value = serde_yaml_ng::from_str(&config)?;
        if !legacy {
            workflow::validate_selection(
                &yaml,
                &receipt,
                read(root, WORKFLOW_VERSION)?.as_deref(),
            )?;
        }
        let registry = !legacy && sources::refresh(&mut files, &yaml)?;
        if registry && receipt["__version"] == 2 {
            if let Some(entries) = receipt["hashes"].as_object() {
                for (key, value) in entries {
                    if key.starts_with(".trellis/spec/")
                        && files.contains_key(key)
                        && value.is_string()
                    {
                        hashes[key] = value.clone();
                    }
                }
            }
        }
        // Prune in memory only. Unowned historical keys cannot authorize migration.
        let agents_owned = read(root, "AGENTS.md")?.is_none_or(|s| {
            s.contains("<!-- TRELLIS:START -->") && s.contains("<!-- TRELLIS:END -->")
        });
        hashes
            .as_object_mut()
            .ok_or("Invalid hashes")?
            .retain(|key, _| {
                // Historical inventories sometimes included generated caches and
                // Finder metadata. Drop ownership only, never remove these files.
                if legacy
                    && ((key.starts_with(".trellis/scripts/")
                        && key.contains("/__pycache__/")
                        && key.ends_with(".pyc"))
                        || key == ".trellis/.DS_Store")
                {
                    return false;
                }
                if key == "AGENTS.md" {
                    agents_owned
                } else {
                    under(key, ".trellis") || files.contains_key(key)
                }
            });
        let manifests = assets["migrations"]
            .as_array()
            .ok_or("Missing migrations")?;
        let pending = |m: &Value| {
            let v = version(m["version"].as_str().unwrap_or_default());
            from != "unknown" && version(from) < v && v <= version(to)
        };
        let bypass = opts.migrate
            && manifests
                .iter()
                .any(|m| pending(m) && m["breaking"] == true)
            && manifests
                .iter()
                .any(|m| pending(m) && m["recommendMigrate"] == true);
        let skip = |p: &str| !bypass && strings(&yaml["update"]["skip"]).any(|dir| under(p, dir));
        let mut plan = Plan {
            moves: vec![],
            blocked: vec![],
            changes: vec![],
            skipped: vec![],
            migrations: BTreeSet::new(),
            cleanup_dirs: vec![],
            repairs: 0,
        };
        for (path, (body, _)) in files {
            if protected(&path) && !(registry && path.starts_with(".trellis/spec/")) {
                continue;
            }
            if skip(&path) {
                plan.skipped.push(path);
                continue;
            }
            let old = read(root, &path)?;
            let saved = hashes[&path].as_str();
            // A pre-existing Antigravity hook file belongs to the user, even on later updates.
            if path == ".agents/hooks.json" && saved.is_none() && old.is_some() {
                continue;
            }
            let (desired, safe) = match &old {
                Some(text) => render(&path, text, body),
                None => (body, false),
            };
            // Some 0.6.17 receipts omit the bundled workflow. Only accept an
            // exact historical body when no receipt exists for this path.
            let safe = safe
                || (path == ".trellis/.gitignore"
                    && old
                        .as_deref()
                        .is_some_and(|s| self.0["legacyIgnore"] == hash(s)))
                || (legacy
                    && saved.is_none()
                    && path == ".trellis/workflow.md"
                    && old.as_deref().is_some_and(|text| {
                        let digest = hash(text);
                        strings(&self.0["legacyWorkflows"]).any(|known| known == digest)
                    }));
            let mut change = Change {
                path,
                previous: old.as_deref().map(hash),
                desired,
                category: "",
                action: "",
            };
            (change.category, change.action) = match &old {
                None if saved.is_some() => ("deleted", "preserve"),
                None => ("new", "add"),
                Some(text) if text == &change.desired => {
                    if saved != change.previous.as_deref()
                        && (saved.is_some() || !change.path.contains(".gitignore"))
                    {
                        plan.repairs += 1;
                    }
                    ("unchanged", "skip")
                }
                Some(_) if saved == change.previous.as_deref() || (saved.is_none() && safe) => {
                    ("auto", "update")
                }
                Some(_) => ("modified", opts.decision(false)),
            };
            if change.action == "confirm" {
                plan.blocked.push(change.path.clone());
            }
            // Raw hashes also detect line ending changes between planning and applying.
            change.previous = old.as_deref().map(transaction::digest);
            plan.changes.push(change);
        }
        if legacy {
            self.plan_native_migration(root, &mut plan, &receipt)?;
            cleanup::plan(root, &mut plan, skip)?;
        }
        for manifest in manifests.iter().filter(|_| !legacy) {
            let active = pending(manifest);
            for item in manifest["migrations"].as_array().into_iter().flatten() {
                let src = item["from"].as_str().ok_or("Missing migration source")?;
                let dest = item["to"].as_str();
                let kind = item["type"].as_str().ok_or("Missing migration type")?;
                if protected(src) || !checked(root, src)?.try_exists()? {
                    continue;
                }
                let target = dest
                    .map(|p| -> Result<bool> { Ok(checked(root, p)?.try_exists()?) })
                    .transpose()?
                    .unwrap_or(false);
                let find = |p: &str| plan.changes.iter().find(|c| c.path == p);
                let status = if kind == "safe-file-delete" {
                    if find(src).is_some() {
                        continue;
                    }
                    if skip(src) {
                        "skip"
                    } else {
                        let digest = hash(&read(root, src)?.ok_or("Missing deletion source")?);
                        if strings(&item["allowed_hashes"]).any(|h| h == digest) {
                            "delete"
                        } else {
                            "skip-modified"
                        }
                    }
                } else {
                    if !active && (dest.is_none() || target) {
                        continue;
                    }
                    let class = if target {
                        let path = dest.unwrap_or_default();
                        if (kind == "rename"
                            && find(path).is_some_and(|c| c.category == "unchanged"))
                            || (kind == "rename-dir" && plan.replaceable(root, path, &hashes)?)
                        {
                            "auto"
                        } else {
                            "conflict"
                        }
                    } else if kind == "rename-dir" {
                        if hashes
                            .as_object()
                            .is_some_and(|map| map.keys().any(|p| under(p, src)))
                        {
                            "auto"
                        } else {
                            "skip"
                        }
                    } else if hashes[src].as_str()
                        == read(root, src)?.as_deref().map(hash).as_deref()
                    {
                        "auto"
                    } else {
                        "confirm"
                    };
                    if !opts.migrate {
                        plan.migrations.insert(format!(
                            "{kind} {src} -> {} [{class}, requires --migrate]",
                            dest.unwrap_or("-")
                        ));
                        continue;
                    }
                    if class == "confirm" {
                        opts.decision(true)
                    } else {
                        class
                    }
                };
                match status {
                    "delete" | "auto" | "overwrite" => {
                        plan.moves.push(Migration {
                            source: src.into(),
                            target: dest.map(str::to_owned),
                            digest: transaction::fingerprint(root, src)?,
                            existing: dest
                                .filter(|_| target)
                                .map(|p| transaction::fingerprint(root, p))
                                .transpose()?,
                        });
                    }
                    "conflict" | "confirm" => plan.blocked.push(src.into()),
                    _ => {}
                }
                plan.migrations.insert(format!(
                    "{kind} {src} -> {} [{status}]",
                    dest.unwrap_or("-")
                ));
            }
        }
        if dry_run {
            let mut report = plan.report(from, to);
            if legacy && !plan.blocked.is_empty() {
                report += &format!("\nBlocked migration: {}", plan.blocked.join(", "));
            }
            return Ok(report);
        }
        if !opts.migrate
            && from != "unknown"
            && manifests
                .iter()
                .any(|m| pending(m) && m["breaking"] == true && m["recommendMigrate"] == true)
            && plan
                .migrations
                .iter()
                .any(|s| s.contains("requires --migrate"))
        {
            return Err("Breaking migration requires --migrate. Preview it with --dry-run".into());
        }
        plan.apply(root, hashes, installed, raw_receipt, to, opts.no_backup)
    }
}
