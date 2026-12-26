use super::manage::checked_material;
use super::*;
use sha2::{Digest, Sha256};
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

pub(super) fn parent_path(task: &Value) -> Option<String> {
    if task["parent"].is_null() {
        return None;
    }
    let name = task["parent"].as_str().unwrap_or_default();
    if component(name).is_err() || name.chars().any(char::is_control) || name == "archive" {
        return Some("unavailable".into());
    }
    Some(format!("{TASKS}/{name}/prd.md"))
}

pub(super) struct Parent {
    pub path: String,
    pub revision: String,
}

impl Parent {
    pub fn read(root: &Path, task: &Value, child: &str) -> Option<Self> {
        let path = parent_path(task)?;
        let revision = || -> Result<String> {
            let dir = path.strip_suffix("/prd.md").ok_or("Invalid parent")?;
            let record = object(&checked_material(root, &format!("{dir}/task.json"))?)?;
            if task["parent"] == child
                || !record["children"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().filter(|id| *id == child).count() == 1)
            {
                return Err("Inconsistent parent link".into());
            }
            let file = checked_material(root, &path)?;
            if !file.is_file() {
                return Err("Missing parent PRD".into());
            }
            let mut hash = Sha256::new();
            let mut input = fs::File::open(file)?;
            let mut bytes = [0; 8192];
            let mut carry = 0;
            let mut has_text = false;
            loop {
                let n = input.read(&mut bytes[carry..])?;
                if n == 0 {
                    break;
                }
                hash.update(&bytes[carry..carry + n]);
                let end = carry + n;
                // Keep a split UTF-8 character for the next read without hashing it twice.
                let valid = match std::str::from_utf8(&bytes[..end]) {
                    Ok(v) => v,
                    Err(e) if e.error_len().is_none() => {
                        std::str::from_utf8(&bytes[..e.valid_up_to()])?
                    }
                    Err(e) => return Err(e.into()),
                };
                if valid.contains('\0') {
                    return Err("Binary parent PRD".into());
                }
                has_text |= !valid.trim().is_empty();
                let start = valid.len();
                carry = end - start;
                bytes.copy_within(start..end, 0);
            }
            if carry != 0 || !has_text {
                return Err("Empty parent PRD".into());
            }
            Ok(format!("{:x}", hash.finalize()))
        };
        let revision = revision().unwrap_or_else(|_| "unavailable".into());
        Some(Self { path, revision })
    }

    fn append_pointer(self, remaining: &mut usize, body: &mut String, omitted: &mut Vec<Value>) {
        let line = format!("Parent: {}\n", self.path);
        let reason = if line.len() <= *remaining {
            *remaining -= line.len();
            body.push_str(&line);
            if self.revision != "unavailable" {
                return;
            }
            "unreadable"
        } else {
            "total_limit"
        };
        omitted.push(json!({"path":self.path,"reason":reason}));
    }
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
                    checked_material(self.root, suffix)?;
                    break;
                }
            }
        }
        let name = self.resolve(input)?;
        let dir = format!("{TASKS}/{name}");
        checked_material(self.root, &format!("{dir}/task.json"))?;
        let task = object(&self.record(&name))?;
        let limits = &self.config["context_injection"];
        let cap = |key: &str, default: usize| match limits[key].as_u64() {
            Some(0) => usize::MAX,
            Some(n) => n as usize,
            None => default,
        };
        let total = cap("max_total_bytes", 131072);
        let file = cap("max_file_bytes", 32768);
        let artifact = cap("max_artifact_bytes", 65536);
        let documents = ["prd.md", "design.md", "implement.md"].map(|name| format!("{dir}/{name}"));
        let mut sources = Vec::new();
        let mut omitted = Vec::new();
        if role != "research" {
            let key = format!("{dir}/{role}.jsonl");
            let path = checked_material(self.root, &key)?;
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
                    let path = manage::material_key(self.root, &dir, &task, path)?;
                    let source = checked_material(self.root, &path)?;
                    if source.is_dir() {
                        continue;
                    }
                    // Fold case variants only when the filesystem resolves both names identically.
                    let mut key = path;
                    for doc in &documents {
                        if key != *doc && key.eq_ignore_ascii_case(doc) && source.is_file() {
                            let canonical = checked_material(self.root, doc)?;
                            if canonical.is_file()
                                && canonical.canonicalize()? == source.canonicalize()?
                            {
                                key = doc.clone();
                                break;
                            }
                        }
                    }
                    sources.push((key, file));
                }
            }
            if sources.is_empty() && self.dispatch(platform).0 != DispatchMode::Inline {
                sources.push((key, 0));
            }
        }
        for (rank, key) in documents.iter().enumerate() {
            if rank == 0 || checked_material(self.root, key)?.try_exists()? {
                sources.push((key.clone(), artifact));
            }
        }
        let mut body = format!("Active task: {dir}\n");
        let pos = body.len();
        if pos > total {
            body.clear();
        }
        // Allocate in priority order, then emit in the original manifest order.
        let mut seen = std::collections::BTreeSet::new();
        sources.retain(|(key, _)| seen.insert(key.clone()));
        let mut order = Vec::new();
        let mut parent = Parent::read(self.root, &task, &name);
        let mut expected = pos
            + parent
                .as_ref()
                .map_or(0, |p| "Parent: \n".len() + p.path.len());
        for (index, (key, limit)) in sources.iter_mut().enumerate() {
            let path = checked_material(self.root, key)?;
            let size = path.metadata().map(|m| m.len() as usize).unwrap_or(0);
            let rank = match documents.iter().position(|doc| doc == key) {
                Some(rank) => {
                    *limit = artifact;
                    rank
                }
                // A file that already requires a follow-up read yields space first.
                None => documents.len() + usize::from(size > *limit),
            };
            expected = expected.saturating_add(key.len() + 5).saturating_add(size);
            order.push((rank, index, path, size));
        }
        order.sort_by_key(|entry| entry.0);
        let mut blocks = vec![(String::new(), None); sources.len()];
        let mut remaining = total.saturating_sub(pos);
        let hint = format!(
            "Inspect omitted via trellis context --mode agent --role {role} --platform {platform} --task <task-dir> --json. Use the path from the first Active task line. Read only missing safe text."
        );
        let short = "Check omitted in agent context JSON.";
        let mut reserved = 0;
        let mut later_docs = order
            .iter()
            .take_while(|x| x.0 < documents.len())
            .map(|x| "\n[total_limit] ".len() + sources[x.1].0.len())
            .sum::<usize>();
        // Charge the pointer after current documents but emit it before all blocks.
        for (rank, index, path, size) in order {
            let (key, limit) = &sources[index];
            let (block, reason) = &mut blocks[index];
            let header = format!("\n## {key}\n");
            // Protect full task documents. Reserve a recovery hint before the first
            // reference or a task document that already cannot fit.
            let reference = rank >= documents.len();
            if reference {
                if let Some(info) = parent.take() {
                    info.append_pointer(&mut remaining, &mut body, &mut omitted);
                }
            } else {
                later_docs -= "\n[total_limit] ".len() + key.len();
            }
            let overflows = size.min(*limit) > remaining.saturating_sub(header.len());
            if reserved == 0 && expected > total && (reference || overflows) {
                let prefix = format!("\n[{} omitted] ", sources.len()).len();
                for msg in [&hint[..], short] {
                    let bytes = msg.len() + prefix;
                    if bytes + later_docs <= remaining {
                        reserved = bytes;
                        remaining -= bytes;
                        break;
                    }
                }
            }
            let mut available = remaining.saturating_sub(header.len());
            if overflows {
                // Leave space for paths of lower-priority documents that cannot be delivered.
                available = available.saturating_sub(later_docs);
            }
            let why = if *limit == 0 {
                "no_entries"
            } else if body.is_empty() || available == 0 {
                "total_limit"
            } else {
                match material(&path, available.min(*limit)) {
                    Ok((s, false)) => {
                        *block = header + &s;
                        remaining -= block.len();
                        continue;
                    }
                    Ok((mut s, true)) => {
                        let notice = "\n[truncated]";
                        s.truncate(s.floor_char_boundary(available.saturating_sub(notice.len())));
                        if !s.is_empty() {
                            *block = header + &s + notice;
                            remaining -= block.len();
                            *reason = Some("truncated");
                            continue;
                        }
                        if *limit < available {
                            "truncated"
                        } else {
                            "total_limit"
                        }
                    }
                    Err(reason) => reason,
                }
            };
            let notice = format!("\n[{why}] {key}");
            if !body.is_empty() && notice.len() <= remaining {
                remaining -= notice.len();
                *block = notice;
            }
            *reason = Some(why);
        }
        if let Some(info) = parent {
            info.append_pointer(&mut remaining, &mut body, &mut omitted);
        }
        for ((key, _), (block, reason)) in sources.into_iter().zip(blocks) {
            body += &block;
            if let Some(why) = reason {
                omitted.push(json!({"path":key,"reason":why}));
            }
        }
        if !omitted.is_empty() && !body.is_empty() {
            for msg in [&hint[..], short] {
                let note = format!("\n[{} omitted] {msg}", omitted.len());
                if note.len() <= remaining + reserved {
                    body += &note;
                    break;
                }
            }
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
