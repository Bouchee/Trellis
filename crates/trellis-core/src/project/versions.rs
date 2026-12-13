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

impl Bundle {
    pub fn versions(&self, root: Option<&Path>) -> Result<Value> {
        let mut data = metadata()?;
        data["cli"] = json!(env!("CARGO_PKG_VERSION"));
        data["workspace"] = Value::Null;
        if let Some(root) = root {
            data["workspace"] = json!({
                "format":marker(root,FORMAT)?,
                "template":marker(root,VERSION)?,
                "legacy_python":checked(&root.join(".trellis"),"scripts/task.py")?.is_file(),
            });
        }
        Ok(data)
    }
}
