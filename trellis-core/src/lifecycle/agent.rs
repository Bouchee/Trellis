use super::*;
use crate::project::checked;
use std::io::Read;

const MARKER: &str = "<!-- trellis-hook-injected -->\n";

// Retain only complete UTF-8 characters when the read limit falls inside a character.
fn material(path: &Path, limit: usize) -> std::result::Result<(String, bool), &'static str> {
    if !path.is_file() {
        return Err("missing");
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| {
            f.take(limit.saturating_add(1) as u64)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| "unreadable")?;
    if bytes.contains(&0) {
        return Err("binary");
    }
    let cut = bytes.len() > limit;
    let s = match std::str::from_utf8(&bytes) {
        Ok(s) => s,
        Err(e) if cut && e.error_len().is_none() => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap()
        }
        Err(_) => return Err("binary"),
    };
    let mut end = limit.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let s = &s[..end];
    if s.trim().is_empty() && !cut {
        return Err("empty");
    }
    Ok((s.to_owned(), cut))
}

impl Store<'_> {
    pub fn agent_context(&self, task: Option<&str>, role: &str, platform: &str) -> Result<Value> {
        if !matches!(role, "implement" | "check" | "research") {
            return Err("Invalid role".into());
        }
        let state;
        let input = match task {
            Some(t) => t,
            None => {
                state = self.current()?;
                state["current_task"]["dir"]
                    .as_str()
                    .ok_or("No active task")?
            }
        };
        if input.trim().is_empty()
            || input.split(['/', '\\']).any(|s| s == "..")
            || Path::new(input).is_symlink()
        {
            return Err("Invalid task reference".into());
        }
        // Preserve system aliases above the checkout, but inspect the path below it before resolution.
        let normalized = normalize_rel_input(input);
        let candidate = Path::new(&normalized);
        if candidate.is_absolute() {
            let root = self.root.canonicalize()?;
            let mut prefix = PathBuf::new();
            for part in candidate.components() {
                prefix.push(part);
                // A bare Windows drive such as C: resolves to its current directory.
                if prefix.is_absolute() && prefix.canonicalize().as_ref().ok() == Some(&root) {
                    let suffix = candidate
                        .strip_prefix(&prefix)?
                        .to_str()
                        .ok_or("Invalid task path")?;
                    checked(self.root, suffix)?;
                    break;
                }
            }
        }
        let name = self.resolve(input)?;
        let dir = format!("{TASKS}/{name}");
        checked(self.root, &format!("{dir}/task.json"))?;
        object(&self.record(&name))?;
        let limits = &self.config["context_injection"];
        let cap = |key: &str, default: usize| match limits[key].as_u64() {
            Some(0) => usize::MAX,
            Some(n) => n as usize,
            None => default,
        };
        let total = cap("max_total_bytes", 131072);
        let file = cap("max_file_bytes", 32768);
        let artifact = cap("max_artifact_bytes", 65536);
        let mut sources = Vec::new();
        let mut omitted = Vec::new();
        if role != "research" {
            let key = format!("{dir}/{role}.jsonl");
            let path = checked(self.root, &key)?;
            if path.is_file() && path.metadata()?.len() > 0 {
                let (text, cut) = match material(&path, 1_048_576) {
                    Ok(data) => data,
                    Err("empty") => (String::new(), false),
                    Err(why) => return Err(format!("{key}: {why}").into()),
                };
                if cut {
                    return Err(format!("{key}: manifest too large").into());
                }
                for line in text.lines().filter(|s| !s.trim().is_empty()) {
                    let row: Value = serde_json::from_str(line)?;
                    if row.get("_example").is_some() || row["type"] == "directory" {
                        continue;
                    }
                    let path = manage::entry_path(&row)?.ok_or("Missing context file path")?;
                    if !checked(self.root, &path)?.is_dir() {
                        sources.push((path, file));
                    }
                }
            }
            if sources.is_empty() && self.dispatch(platform).0 != DispatchMode::Inline {
                sources.push((key, 0));
            }
        }
        for name in ["prd.md", "design.md", "implement.md"] {
            let key = format!("{dir}/{name}");
            if name == "prd.md" || checked(self.root, &key)?.try_exists()? {
                sources.push((key, artifact));
            }
        }
        let mut body = format!("Active task: {dir}\n");
        let pos = body.len();
        if pos > total {
            body.clear();
        }
        let mut seen = std::collections::BTreeSet::new();
        for (key, limit) in sources {
            if !seen.insert(key.clone()) {
                continue;
            }
            let path = checked(self.root, &key)?;

            let header = format!("\n## {key}\n");
            let left = total.saturating_sub(body.len());
            let available = left.saturating_sub(header.len());
            let why = if limit == 0 {
                "no_entries"
            } else if body.is_empty() || available == 0 {
                "total_limit"
            } else {
                match material(&path, available.min(limit)) {
                    Ok((s, false)) => {
                        body += &header;
                        body += &s;
                        continue;
                    }
                    Ok((s, true)) => {
                        let notice = "\n[truncated]";
                        let mut n = s.len().min(available.saturating_sub(notice.len()));
                        while !s.is_char_boundary(n) {
                            n -= 1;
                        }
                        if n > 0 {
                            body += &header;
                            body += &s[..n];
                            body += notice;
                            omitted.push(json!({"path":key,"reason":"truncated"}));
                            continue;
                        }
                        if s.is_empty() && limit < available {
                            "truncated"
                        } else {
                            "total_limit"
                        }
                    }
                    Err(reason) => reason,
                }
            };
            let notice = format!("\n[{why}] {key}");
            if !body.is_empty() && notice.len() <= left {
                body += &notice
            }
            omitted.push(json!({"path":key,"reason":why}));
        }
        if omitted.is_empty() {
            if !body.is_empty() && body.len() + MARKER.len() <= total {
                body.insert_str(pos, MARKER)
            } else {
                omitted.push(json!({"path":dir,"reason":"total_limit"}))
            }
        }
        Ok(
            json!({"task":dir,"role":role,"body":body,"complete":omitted.is_empty(),"omitted":omitted}),
        )
    }
}
