use super::*;

// Children precede parents. Never walk arbitrary workspace directories.
pub(super) const DIRS: &[&str] = &[
    ".trellis/scripts/common/__pycache__",
    ".trellis/scripts/hooks/__pycache__",
    ".trellis/scripts/__pycache__",
    ".trellis/scripts/common",
    ".trellis/scripts/hooks",
    ".trellis/scripts",
    ".codex/hooks/__pycache__",
    ".codex/hooks",
    ".codex/skills",
    ".factory/hooks/__pycache__",
    ".factory/hooks",
];

fn cache_source(key: &str) -> Option<(String, [u8; 4])> {
    let (parent, name) = key.split_once("/__pycache__/")?;
    let (stem, tag) = name.strip_suffix(".pyc")?.rsplit_once(".cpython-")?;
    let magic = match tag
        .strip_suffix(".opt-1")
        .or_else(|| tag.strip_suffix(".opt-2"))
        .unwrap_or(tag)
    {
        "312" => [0xcb, 13, 13, 10],
        "313" => [0xf3, 13, 13, 10],
        "314" => [0x2b, 14, 13, 10],
        _ => return None,
    };
    Some((format!("{parent}/{stem}.py"), magic))
}

pub(super) fn plan(root: &Path, plan: &mut Plan, skip: impl Fn(&str) -> bool) -> Result<()> {
    plan_markers(root, plan, &skip)?;
    let mut retiring: BTreeSet<_> = plan.moves.iter().map(|m| m.source.clone()).collect();
    for &dir in DIRS {
        let path = checked(root, dir)?;
        if skip(dir) || !path.is_dir() {
            continue;
        }
        let mut empty = true;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                empty = false;
                continue;
            };
            let key = format!("{dir}/{name}");
            if retiring.contains(&key) {
                continue;
            }
            if let Some((source, magic)) = cache_source(&key) {
                if retiring.contains(&source)
                    && !skip(&key)
                    && entry.file_type()?.is_file()
                    && (64..=4194304).contains(&entry.metadata()?.len())
                {
                    let body = fs::read(checked(root, &key)?)?;
                    if body.starts_with(&magic)
                        && matches!(body.get(4..8), Some([0 | 1 | 3, 0, 0, 0]))
                        && matches!(body.get(16), Some(0x63 | 0xe3))
                    {
                        plan.migrations
                            .insert(format!("retire {key} [Python cache]"));
                        plan.moves.push(Migration {
                            source: key,
                            target: None,
                            digest: format!("file:{:x}", Sha256::digest(body)),
                            existing: None,
                        });
                        continue;
                    }
                }
            }
            empty = false;
        }
        if empty {
            plan.cleanup_dirs.push(dir.to_owned());
            retiring.insert(dir.to_owned());
            plan.migrations.insert(format!("prune {dir} [if empty]"));
        }
    }
    Ok(())
}

const RUNTIME: &str = ".trellis/.runtime";

fn hex_digest(bytes: &[u8]) -> bool {
    bytes.len() == 64
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

// Match only the legacy writer's direct children, including its sanitized session keys.
pub(super) fn marker(root: &Path, key: &str) -> Result<Option<Vec<u8>>> {
    let Some(name) = key
        .strip_prefix(".trellis/.runtime/")
        .and_then(|s| s.strip_suffix(".marker"))
    else {
        return Ok(None);
    };
    let idle = name
        .strip_prefix("idle-")
        .is_some_and(|s| hex_digest(s.as_bytes()));
    let update = name.strip_prefix("update-check-").is_some_and(|s| {
        (1..=160).contains(&s.len())
            && s.as_bytes()[0].is_ascii_alphanumeric()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    });
    if !idle && !update {
        return Ok(None);
    }
    let path = checked(root, key)?;
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > 64 {
        return Ok(None);
    }
    let body = fs::read(path)?;
    Ok(((idle && hex_digest(&body))
        || (update && matches!(body.as_slice(), b"checked\n" | b"checked\r\n")))
    .then_some(body))
}

fn plan_markers(root: &Path, plan: &mut Plan, skip: &impl Fn(&str) -> bool) -> Result<()> {
    if skip(RUNTIME) {
        return Ok(());
    }
    let dir = checked(root, RUNTIME)?;
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let key = format!("{RUNTIME}/{name}");
        if skip(&key) || !entry.file_type()?.is_file() {
            continue;
        }
        if let Some(body) = marker(root, &key)? {
            plan.migrations
                .insert(format!("retire {key} [legacy marker]"));
            plan.moves.push(Migration {
                source: key,
                target: None,
                digest: format!("file:{:x}", Sha256::digest(body)),
                existing: None,
            });
        }
    }
    Ok(())
}
