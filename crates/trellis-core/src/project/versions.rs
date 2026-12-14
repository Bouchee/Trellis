use super::*;

const FORMAT: &str = ".trellis/.format-version";

fn metadata() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "../../assets/versions.json"
    ))?)
}

fn marker(root: &Path, name: &str) -> Result<Option<String>> {
    // Lifecycle operations permit a shared .trellis root, never a linked marker.
    let path = checked(
        &root.join(".trellis"),
        name.strip_prefix(".trellis/").ok_or("Invalid marker")?,
    )?;
    if !path.try_exists()? {
        return Ok(None);
    }
    if !path.is_file() || path.metadata()?.len() > 256 {
        return Err(format!("Invalid version marker: {name}").into());
    }
    Ok(Some(fs::read_to_string(path)?.trim().to_owned()))
}

pub fn check_format(root: &Path) -> Result<()> {
    if let Some(found) = marker(root, FORMAT)? {
        let supported = metadata()?["format"].to_string();
        if found != supported {
            return Err(format!("Unsupported workspace format {found:?} (supported {supported}). Use a compatible CLI.").into());
        }
    }
    Ok(())
}

fn scan_scripts(
    root: &Path,
    dir: &str,
    known: &Value,
    receipts: &Value,
    rows: &mut BTreeMap<String, String>,
) -> Result<()> {
    let base = checked(root, dir)?;
    if !base.try_exists()? {
        return Ok(());
    }
    if dir.matches('/').count() > 32 {
        return Err("Script tree too deep".into());
    }
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid script name")?;
        let key = format!("{dir}/{name}");
        let path = checked(root, &key)?;
        if entry.file_type()?.is_dir() {
            scan_scripts(root, &key, known, receipts, rows)?;
            continue;
        }
        let status = if !entry.file_type()?.is_file() || known.get(&key).is_none() {
            "unknown"
        } else if entry.metadata()?.len() > 4_194_304 {
            "modified"
        } else {
            let body = fs::read(&path)?;
            let digest = std::str::from_utf8(&body).ok().map(hash);
            match digest {
                Some(d) if strings(&known[&key]).any(|h| h == d) => {
                    if receipts[&key].as_str() == Some(&d) {
                        "verified"
                    } else {
                        "unconfirmed"
                    }
                }
                _ => "modified",
            }
        };
        rows.insert(key, status.into());
    }
    Ok(())
}

impl Bundle {
    /// Read-only inventory. No classification authorizes deletion.
    pub fn migration_check(&self, root: &Path) -> Result<Value> {
        check_format(root)?;
        let known = &self.0["legacyScripts"];
        if !known.is_object() {
            return Err("Requires native templates".into());
        }
        let receipts = install::hashes(root)?;
        let mut rows = BTreeMap::new();
        scan_scripts(root, ".trellis/scripts", known, &receipts, &mut rows)?;
        Ok(json!({"scripts":rows,"read_only":true}))
    }

    pub fn versions(&self, root: Option<&Path>) -> Result<Value> {
        let mut data = metadata()?;
        data["cli"] = json!(env!("CARGO_PKG_VERSION"));
        data["workspace"] = Value::Null;
        if let Some(root) = root {
            data["workspace"] = json!({
                "format":marker(root,FORMAT)?,
                "version":marker(root,VERSION)?,
                "workflow":marker(root,WORKFLOW_VERSION)?,
                "legacy_python":checked(&root.join(".trellis"),"scripts/task.py")?.is_file(),
            });
        }
        Ok(data)
    }
}
