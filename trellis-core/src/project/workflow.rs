//! Switch one workflow under the project update lock. Leave the workspace version intact.
use super::sources::{CONFIG, WORKFLOW};
use super::*;

const BACKUP: &str = ".trellis/.backup-workflow.json";
const PREVIEW: &str = ".trellis/workflow.md.new";
const UPSTREAM: &str = include_str!("../../assets/upstream-rust.md");
const UPSTREAM_VERSION: &str = "upstream@0.6.17";
const UPSTREAM_COMMIT: &str = "833a5846d18ad7a5ccd8c41c876d89cc936f5fd9";

pub enum WorkflowAction<'a> {
    List,
    Select(&'a str),
    Update,
    Rollback,
}

pub struct WorkflowOptions<'a> {
    pub action: WorkflowAction<'a>,
    pub source: Option<&'a str>,
    pub dry_run: bool,
    pub create_new: bool,
    pub force: bool,
}

pub(super) struct Template {
    pub body: String,
    pub version: String,
    pub origin: Value,
}

pub(super) fn validate_id(id: &str) -> Result<()> {
    if id.trim().is_empty() || id.len() > 240 || id.chars().any(char::is_control) {
        return Err("Invalid workflow identifier".into());
    }
    Ok(())
}

pub(super) fn variant(id: &str, source: Option<&str>) -> Result<Template> {
    validate_id(id)?;
    if id == "upstream" && source.is_none() {
        return Ok(Template {
            body: UPSTREAM.to_owned(),
            version: UPSTREAM_VERSION.to_owned(),
            origin: json!({"id":id,"revision":UPSTREAM_COMMIT}),
        });
    }
    let source = source.unwrap_or(sources::DEFAULT);
    let (body, revision) = sources::fetch_workflow(source, id)?;
    Ok(Template {
        body,
        version: format!("custom:{id}"),
        origin: json!({"id":id, "source":source, "revision":revision}),
    })
}

pub(super) fn selection(yaml: &Value) -> Result<&str> {
    let id = match yaml.get("workflow_template") {
        None => "native",
        Some(value) => value
            .as_str()
            .ok_or("Expected workflow_template to be a string")?,
    };
    validate_id(id)?;
    Ok(id)
}

pub(super) fn validate_selection(
    yaml: &Value,
    receipt: &Value,
    marker: Option<&str>,
) -> Result<()> {
    let id = selection(yaml)?;
    // The config alone cannot reassign a workflow installed by a previous CLI.
    let selected = marker.map(str::trim).map(|label| {
        if label.starts_with("upstream@") {
            "upstream"
        } else {
            label.strip_prefix("custom:").unwrap_or("native")
        }
    });
    if receipt
        .get("workflow")
        .is_some_and(|origin| origin["id"] != id)
        || selected.is_some_and(|name| name != id)
    {
        return Err(
            "Workflow selection changed. Restore workflow_template before updating.".into(),
        );
    }
    Ok(())
}

// Validate the decoded mapping as well as the line edit. Comments are project data.
fn mapping(text: &str) -> Result<Value> {
    let yaml: serde_yaml_ng::Value = serde_yaml_ng::from_str(text)?;
    if yaml.is_null() {
        return Ok(json!({}));
    }
    if !yaml.is_mapping() {
        return Err("Expected a YAML mapping in .trellis/config.yaml".into());
    }
    Ok(serde_json::to_value(yaml)?)
}

pub(super) fn select_config(text: &str, id: &str) -> Result<String> {
    validate_id(id)?;
    let mut yaml = mapping(text)?;
    if selection(&yaml)? == id {
        return Ok(text.into());
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!("workflow_template: {}", json!(id));
    let mut result = text.to_owned();
    if let Some(old) = yaml.get("workflow_template") {
        let prefix = "workflow_template:";
        let start = text
            .match_indices(prefix)
            .find(|(i, _)| *i == 0 || text.as_bytes()[i - 1] == b'\n')
            .map(|(i, _)| i)
            .ok_or("Use a plain top-level workflow_template field")?;
        let raw = text[start..]
            .lines()
            .next()
            .ok_or("Missing workflow_template")?;
        if mapping(raw)?.get("workflow_template") != Some(old) {
            return Err("Use a single-line workflow_template value".into());
        }
        let end = start + raw.len();
        let leading = &text[..start];
        let trailing = &text[end..];
        let blank = leading
            .strip_suffix(newline)
            .is_some_and(|s| s.is_empty() || s.ends_with(newline));
        let generated = raw == format!("{prefix} {old}")
            && (blank || (trailing == newline && leading.ends_with(newline)));
        if id == "native" && generated {
            let next = if trailing.starts_with(newline) {
                end + newline.len()
            } else {
                end
            };
            result.replace_range(start - newline.len()..next, "");
            yaml.as_object_mut()
                .ok_or("Invalid config")?
                .remove("workflow_template");
        } else {
            let scalar = raw[prefix.len()..].trim_start();
            let original = old.as_str().ok_or("Invalid workflow_template")?;
            let quoted = json!(original).to_string();
            let (prior, value) = if scalar.starts_with(&quoted) {
                (quoted, json!(id).to_string())
            } else if scalar.starts_with('\'') {
                (
                    format!("'{}'", original.replace('\'', "''")),
                    format!("'{}'", id.replace('\'', "''")),
                )
            } else {
                let plain = serde_yaml_ng::from_str::<Value>(id).is_ok_and(|v| v == id);
                (
                    original.to_owned(),
                    if plain {
                        id.to_owned()
                    } else {
                        json!(id).to_string()
                    },
                )
            };
            if !scalar.starts_with(&prior) {
                return Err("Unsupported workflow_template value".into());
            }
            let index = end - scalar.len();
            result.replace_range(index..index + prior.len(), &value);
            yaml["workflow_template"] = json!(id);
        }
    } else {
        result.push_str(&format!("{newline}{line}{newline}"));
        yaml["workflow_template"] = json!(id);
    }
    if mapping(&result)? != yaml {
        return Err("Cannot change workflow_template without affecting other settings".into());
    }
    Ok(result)
}

// Cargo test enables serde_json/preserve_order. Both builds must read the same backup.
fn backup_checksum(data: &mut Value) -> String {
    data.sort_all_objects();
    hash(&data.to_string())
}

fn backup_data(raw: &str) -> Result<Value> {
    let mut data: Value = serde_json::from_str(raw)?;
    let sum = data
        .as_object_mut()
        .and_then(|obj| obj.remove("checksum"))
        .ok_or("Invalid workflow backup")?;
    if sum != backup_checksum(&mut data) {
        return Err("Workflow backup checksum mismatch".into());
    }
    Ok(data)
}

fn required(root: &Path, path: &str) -> Result<String> {
    update::read(root, path)?
        .ok_or_else(|| format!("Missing {path}. Check workspace initialization.").into())
}

fn report(id: &str, body: &str, marker: &str, origin: &Value, tracked: &Value) -> String {
    let digest = hash(body);
    let state = if *tracked == digest {
        "clean"
    } else {
        "locally modified or untracked"
    };
    let source =
        origin["source"]
            .as_str()
            .unwrap_or(if id == "native" || marker.starts_with("upstream@") {
                "bundled"
            } else {
                "unknown"
            });
    let revision = origin["revision"].as_str().unwrap_or(marker);
    let mut info = format!("Workflow: {id} ({marker})\nSource: {source}\nRevision: {revision}\nSHA-256 (LF): {digest} ({state})");
    if body.contains(".trellis/scripts/") {
        info.push_str("\nWarning: references legacy scripts. Use a Rust-compatible workflow.");
    }
    if !body.lines().any(|line| line.trim() == "## Phase Index") {
        info.push_str("\nNo Phase Index. Follow .trellis/workflow.md directly.");
    }
    info
}

fn create_preview(root: &Path, body: String) -> Result<String> {
    let _lock = update::lock(root)?;
    let preview = checked(root, PREVIEW)?;
    if let Some(old) = update::read(root, PREVIEW)? {
        if old != body {
            return Err(format!("Refusing to replace existing {PREVIEW}").into());
        }
    } else {
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new_in(checked(root, ".trellis")?)?;
        tmp.write_all(body.as_bytes())?;
        tmp.persist_noclobber(preview)?;
    }
    Ok(format!("Preview: {PREVIEW}. Active workflow unchanged."))
}

impl Bundle {
    fn workflow_template(&self, id: &str, source: Option<&str>) -> Result<Template> {
        if id != "native" {
            return variant(id, source);
        }
        if source.is_some() {
            return Err("native is bundled. Omit --workflow-source.".into());
        }
        let mut files = self.expand(&self.host()["projects"]["fullstack"])?;
        Ok(Template {
            body: files.remove(WORKFLOW).ok_or("Missing native workflow")?.0,
            version: files
                .remove(WORKFLOW_VERSION)
                .ok_or("Missing native workflow version")?
                .0,
            origin: Value::Null,
        })
    }

    pub fn workflow(&self, root: &Path, opts: WorkflowOptions<'_>) -> Result<String> {
        use WorkflowAction::*;
        check_format(root)?;
        if checked(root, ".trellis/scripts/task.py")?.is_file() {
            return Err("Migrate the legacy workspace before switching workflows.".into());
        }
        let original = required(root, RECEIPT)?;
        let mut receipt: Value = serde_json::from_str(&original)?;
        if receipt["__version"] != 2 || !receipt["hashes"].is_object() {
            return Err("Expected a native template receipt".into());
        }
        let config = required(root, CONFIG)?;
        let yaml = mapping(&config)?;
        let current = selection(&yaml)?;
        let marker = required(root, WORKFLOW_VERSION)?;
        let existing = update::read(root, WORKFLOW)?;
        let active = existing.as_deref().unwrap_or_default();
        let tracked = receipt["hashes"][WORKFLOW].clone();
        let origin = receipt["workflow"].clone();
        let marker_changed = receipt["hashes"][WORKFLOW_VERSION]
            .as_str()
            .is_some_and(|h| h != hash(&marker));
        let mut status = if existing.is_some() {
            report(current, active, marker.trim(), &origin, &tracked)
        } else {
            format!("Workflow: {current} (missing {WORKFLOW}). Run trellis workflow --update to restore it.")
        };
        if marker_changed {
            status.push_str("\nWarning: .workflow-version does not match the template receipt.");
        }
        if matches!(opts.action, List) {
            let mut info = format!(
                "{status}\nAvailable: native (bundled), upstream (bundled, Rust adaptation)"
            );
            if let Some(source) = opts.source {
                for id in sources::list_workflows(source)? {
                    info.push_str(&format!("\n  {id} (registry)"));
                }
            }
            if validate_selection(&yaml, &receipt, Some(&marker)).is_err() {
                info.push_str("\nWarning: workflow_template and receipt disagree.");
            }
            return Ok(info);
        }
        validate_selection(&yaml, &receipt, Some(&marker))?;
        if marker_changed {
            return Err(
                "Modified .workflow-version. Restore the original marker before switching.".into(),
            );
        }
        let previous = update::read(root, BACKUP)?;
        let saved = previous.as_deref().map(backup_data).transpose()?;
        let active_hash = hash(active);
        let modified = existing.is_some() && tracked != active_hash;
        let (id, target, restore_hash) = match opts.action {
            List => unreachable!(),
            Select(id) => {
                let source = opts.source.or_else(|| {
                    if id == current {
                        origin["source"].as_str()
                    } else {
                        None
                    }
                });
                if source.is_none() && !matches!(id, "native" | "upstream") {
                    return Err("Specify --workflow-source to select a registry workflow.".into());
                }
                (id.to_owned(), self.workflow_template(id, source)?, None)
            }
            Update => {
                let source = opts.source.or_else(|| origin["source"].as_str());
                if current != "native"
                    && source.is_none()
                    && !(current == "upstream" && marker.trim().starts_with("upstream@"))
                {
                    return Err(
                        "Unknown workflow source. Specify --workflow-source to update.".into(),
                    );
                }
                (
                    current.to_owned(),
                    self.workflow_template(current, source)?,
                    None,
                )
            }
            Rollback => {
                let saved = saved.ok_or("No workflow backup")?;
                let get = |k: &str| saved[k].as_str().ok_or("Invalid workflow backup");
                if saved["after"] != json!([current, marker, tracked, origin]) {
                    return Err("Backup does not match the installed workflow".into());
                }
                let id = get("id")?.to_owned();
                validate_id(&id)?;
                (
                    id,
                    Template {
                        body: get("body")?.into(),
                        version: get("version")?.into(),
                        origin: saved["origin"].clone(),
                    },
                    Some(saved["tracked"].clone()),
                )
            }
        };
        let next_config = select_config(&config, &id)?;
        let legacy = target.body.contains(".trellis/scripts/");
        let digest = hash(&target.body);
        let conflict = modified && digest != active_hash;
        if opts.dry_run {
            let mut text = format!(
                "{status}\nTarget: {id} ({})\nTarget SHA-256 (LF): {digest}",
                target.version
            );
            if target.origin != origin {
                text.push_str(&format!(
                    "\nTarget source: {}\nTarget revision: {}",
                    target.origin["source"].as_str().unwrap_or("bundled"),
                    target.origin["revision"]
                        .as_str()
                        .unwrap_or(&target.version)
                ));
            }
            if next_config != config {
                text.push_str("\nChange only workflow_template in .trellis/config.yaml.");
            }
            if marker != target.version {
                text.push_str("\nChange .trellis/.workflow-version.");
            }
            if legacy {
                text.push_str("\nWarning: target references legacy scripts.");
            }
            if existing.is_none() {
                text.push_str("\nRestore missing .trellis/workflow.md.");
            } else if digest != active_hash {
                text.push_str("\nReplace .trellis/workflow.md and keep a local rollback copy.");
            }
            if conflict && !opts.force {
                text.push_str("\nLocal edits require --force or --create-new.");
            }
            if target.version == UPSTREAM_VERSION {
                text.push_str(
                    "\nUpstream triage can ask about creating tasks for simple requests.",
                );
            }
            if digest == active_hash && id == current {
                text.push_str("\nWorkflow content unchanged.");
            }
            return Ok(format!("{text}\nNo files written."));
        }
        if opts.create_new {
            return create_preview(root, target.body);
        }
        if conflict && !opts.force {
            return Err(
                "Local workflow edits. Use --create-new to review or --force to replace.".into(),
            );
        }

        if receipt["hashes"][CONFIG] == hash(&config) {
            receipt["hashes"][CONFIG] = json!(hash(&next_config));
        }
        receipt["hashes"][WORKFLOW_VERSION] = json!(hash(&target.version));
        let next_hash = restore_hash.unwrap_or_else(|| json!(digest));
        if next_hash.is_null() {
            receipt["hashes"].as_object_mut().unwrap().remove(WORKFLOW);
        } else {
            receipt["hashes"][WORKFLOW] = next_hash.clone();
        }
        if target.origin.is_null() {
            receipt.as_object_mut().unwrap().remove("workflow");
        } else {
            receipt["workflow"] = target.origin.clone();
        }
        if current == id
            && marker == target.version
            && active_hash == digest
            && origin["source"] == target.origin["source"]
            && origin["id"] == target.origin["id"]
            && tracked == next_hash
        {
            return Ok("Workflow already up to date.".into());
        }
        let mut backup = json!({
            "after":[id,target.version,next_hash,target.origin],
            "id":current, "version":marker, "body":active, "origin":origin,"tracked":tracked,
        });
        backup["checksum"] = json!(backup_checksum(&mut backup));
        let _lock = update::lock(root)?;
        // The registry fetch can be slow. Recheck the exact inputs inside the shared update lock.
        for (key, expected) in [
            (CONFIG, &config),
            (WORKFLOW_VERSION, &marker),
            (RECEIPT, &original),
        ] {
            if required(root, key)? != *expected {
                return Err(format!("Changed during workflow selection: {key}").into());
            }
        }
        if update::read(root, WORKFLOW)? != existing {
            return Err("Workflow changed during selection".into());
        }
        if update::read(root, BACKUP)? != previous {
            return Err("Workflow backup changed during selection".into());
        }
        let mut writes = BTreeMap::from([
            (WORKFLOW.into(), target.body),
            (WORKFLOW_VERSION.into(), target.version),
            (CONFIG.into(), next_config),
            (RECEIPT.into(), serde_json::to_string_pretty(&receipt)?),
        ]);
        if existing.is_some() {
            writes.insert(BACKUP.into(), serde_json::to_string_pretty(&backup)?);
        }
        install::execute(root, writes)?;
        let mut message = format!("Selected {id} ({WORKFLOW}).");
        if existing.is_some() {
            message.push_str(" Run trellis workflow --rollback to restore the previous workflow.");
        }
        if legacy {
            message.push_str(
                "\nWarning: this workflow references legacy scripts. Check Rust CLI compatibility.",
            );
        }
        Ok(message)
    }
}
