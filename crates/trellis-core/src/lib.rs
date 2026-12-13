use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io, path::Path};

pub fn developer(root: &Path) -> Option<String> {
    std::env::var("TRELLIS_DEVELOPER")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            fs::read_to_string(root.join(".trellis/.developer"))
                .ok()?
                .lines()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix("name=")
                        .map(|s| s.trim().to_owned())
                })
                .filter(|s| !s.is_empty())
        })
}

pub fn tasks(root: &Path, status: Option<&str>, owner: Option<&str>) -> io::Result<Vec<Value>> {
    let dir = root.join(".trellis/tasks");
    let mut records = BTreeMap::new();
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path().join("task.json");
        if name == "archive" || !path.is_file() {
            continue;
        }
        let data = fs::read(path).and_then(|bytes| {
            serde_json::from_slice::<serde_json::Map<String, Value>>(&bytes)
                .map_err(io::Error::other)
        });
        match data {
            Ok(map) => {
                records.insert(name, Value::Object(map));
            }
            Err(e) => eprintln!("[WARN] Skipping task '{name}': {e}"),
        }
    }
    Ok(records
        .iter()
        .filter_map(|(name, t)| project(name, t, &records, status, owner))
        .collect())
}

fn project(
    name: &str,
    t: &Value,
    all: &BTreeMap<String, Value>,
    status: Option<&str>,
    owner: Option<&str>,
) -> Option<Value> {
    let field = |key: &str| t[key].as_str().filter(|s| !s.is_empty());
    let state = field("status").unwrap_or("unknown");
    if status.is_some_and(|s| s != state)
        || owner.is_some_and(|s| s != field("assignee").unwrap_or("-"))
    {
        return None;
    }
    let children = t["children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    // Resolve children before applying filters to the visible list.
    let active = state == "planning"
        && children
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|id| all.get(id))
            .any(|child| child["status"] != "planning");
    Some(json!({
        "dir":format!(".trellis/tasks/{name}"),"id":field("id").unwrap_or(name),
        "title":field("title").or_else(||field("name")).unwrap_or("unknown"),
        "status":state,"display_status":if active{"active"}else{state},
        "priority":field("priority").unwrap_or("P2"),"assignee":field("assignee"),
        "parent":t["parent"],"children":children,"package":t["package"]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_child_still_activates_parent() {
        let parent = json!({"status":"planning","children":["child"],"assignee":"dev"});
        let all = BTreeMap::from([("child".to_owned(), json!({"status":"in_progress"}))]);
        let row = project("parent", &parent, &all, Some("planning"), Some("dev")).unwrap();
        assert_eq!(row["display_status"], "active");
        assert_eq!(row["status"], "planning");
        assert!(project("parent", &parent, &all, Some("active"), None).is_none());
        assert!(project("parent", &parent, &all, None, Some("other")).is_none());
    }

    #[test]
    fn malformed_tasks_and_archive_are_skipped() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "trellis-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        for (name, body) in [
            ("archive", "{}"),
            ("broken", "{"),
            ("array", "[]"),
            ("valid", "{}"),
        ] {
            let dir = root.join(".trellis/tasks").join(name);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("task.json"), body)?;
        }
        let rows = tasks(&root, None, None)?;
        fs::remove_dir_all(root)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], "valid");
        Ok(())
    }
}
pub mod lifecycle;
