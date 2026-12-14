use super::*;
use std::collections::BTreeSet;

fn package(root: &Path) -> Value {
    fs::read(root.join("package.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn toml_file(root: &Path, name: &str) -> toml::Table {
    fs::read_to_string(root.join(name))
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_default()
}

impl Bundle {
    pub(super) fn kind(&self, root: &Path) -> &'static str {
        let manifest = package(root);
        let has = |key: &str| {
            strings(&self.0[key]).any(|file| {
                if file.contains('*') {
                    fs::read_dir(root)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|e| e.file_name().to_string_lossy().ends_with(&file[1..]))
                } else {
                    root.join(file).exists()
                }
            }) || strings(&self.0[format!("{key}Deps")]).any(|d| {
                ["dependencies", "devDependencies"]
                    .iter()
                    .any(|section| manifest[section].get(d).is_some())
            })
        };
        match (has("frontend"), has("backend")) {
            (true, false) => "frontend",
            (false, true) => "backend",
            _ => "fullstack",
        }
    }
}

pub(super) struct Package {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) kind: &'static str,
    pub(super) submodule: bool,
    pub(super) git: bool,
}

fn name(root: &Path) -> Option<String> {
    if let Some(n) = package(root)["name"].as_str() {
        return Some(n.to_owned());
    }
    for (file, section) in [("Cargo.toml", "package"), ("pyproject.toml", "project")] {
        if let Some(n) = toml_file(root, file)
            .get(section)
            .and_then(|v| v.get("name"))
            .and_then(|s| s.as_str())
        {
            return Some(n.to_owned());
        }
    }
    if let Ok(go) = fs::read_to_string(root.join("go.mod")) {
        if let Some(line) = go.lines().find_map(|s| s.strip_prefix("module ")) {
            return line.trim().rsplit('/').next().map(str::to_owned);
        }
    }
    root.file_name()?.to_str().map(str::to_owned)
}

fn patterns(root: &Path) -> Result<Vec<String>> {
    let pnpm = root.join("pnpm-workspace.yaml");
    if pnpm.is_file() {
        let yaml: Value = serde_yaml_ng::from_slice(&fs::read(pnpm)?)?;
        if yaml["packages"].is_array() {
            return Ok(strings(&yaml["packages"]).map(str::to_owned).collect());
        }
    }
    let pkg = package(root);
    let ws = &pkg["workspaces"];
    let npm = if ws.is_array() { ws } else { &ws["packages"] };
    if npm.is_array() {
        return Ok(strings(npm).map(str::to_owned).collect());
    }
    for (file, keys) in [
        ("Cargo.toml", &["workspace"][..]),
        ("pyproject.toml", &["tool", "uv", "workspace"][..]),
    ] {
        let table = toml_file(root, file);
        let ws = keys
            .iter()
            .skip(1)
            .fold(table.get(keys[0]), |val, k| val.and_then(|v| v.get(k)));
        if let Some(members) = ws.and_then(|v| v.get("members")).and_then(|v| v.as_array()) {
            return Ok(members
                .iter()
                .filter_map(|m| m.as_str().map(str::to_owned))
                .collect());
        }
    }
    if let Ok(go) = fs::read_to_string(root.join("go.work")) {
        let mut paths = vec![];
        let mut block = false;
        for line in go.lines() {
            let s = line.split("//").next().unwrap_or("").trim();
            match s {
                "use (" => block = true,
                ")" => block = false,
                "" => continue,
                _ if block => paths.push(s.to_owned()),
                _ => {
                    if let Some(p) = s.strip_prefix("use ") {
                        paths.push(p.trim().to_owned());
                    }
                }
            }
        }
        return Ok(paths);
    }
    Ok(vec![])
}

impl Bundle {
    pub(super) fn packages(&self, root: &Path, mode: Option<bool>) -> Result<Vec<Package>> {
        if mode == Some(false) {
            return Ok(vec![]);
        }
        let mut paths = vec![];
        let mut excluded = BTreeSet::new();
        let mut modules = BTreeMap::new();
        if let Ok(contents) = fs::read_to_string(root.join(".gitmodules")) {
            let mut id = None;
            for line in contents.lines().map(str::trim) {
                if let Some(s) = line
                    .strip_prefix("[submodule \"")
                    .and_then(|s| s.strip_suffix("\"]"))
                {
                    id = Some(s);
                }
                if let Some(("path", path)) =
                    line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
                {
                    if let Some(name) = id {
                        modules.insert(path.to_owned(), name.to_owned());
                    }
                }
            }
        }
        let specs = patterns(root)?;
        let poly = specs.is_empty() && modules.is_empty();
        let base = glob::Pattern::escape(&root.to_string_lossy().replace('\\', "/"));
        for pattern in specs {
            let pat = pattern.trim_start_matches('!').trim_start_matches("./");
            if pat.is_empty() || pat == "." {
                continue;
            }
            if pat.split('/').any(|p| p == "..") || pat.contains([':', '\\']) {
                return Err("Invalid workspace pattern".into());
            }
            for path in glob::glob(&format!("{base}/{pat}"))? {
                let path = path?;
                if !path.is_dir() || path == root {
                    continue;
                }
                let rel = path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/");
                if pattern.starts_with('!') {
                    excluded.insert(rel);
                } else {
                    paths.push(rel);
                }
            }
        }
        paths.extend(modules.keys().cloned());
        if poly {
            for pat in ["*/.git", "*/*/.git"] {
                for entry in glob::glob(&format!("{base}/{pat}"))? {
                    let path = entry?;
                    let rel = path
                        .parent()
                        .ok_or("Invalid repository")?
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .replace('\\', "/");
                    if !rel.starts_with('.') && !rel.starts_with("node_modules/") {
                        paths.push(rel);
                    }
                }
            }
            if paths.len() < 2 {
                paths.clear();
            }
        }
        let mut packages = vec![];
        let mut names = BTreeSet::new();
        for path in paths {
            if !excluded.insert(path.clone()) {
                continue;
            }
            let dir = checked(root, &path)?;
            let raw = modules
                .get(&path)
                .cloned()
                .or_else(|| name(&dir))
                .ok_or("Missing package name")?;
            let key = raw
                .strip_prefix('@')
                .and_then(|s| s.split_once('/'))
                .map_or(raw.as_str(), |(_, n)| n);
            if key.is_empty()
                || key == "."
                || key == ".."
                || !key
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_.".contains(c))
                || !names.insert(key.to_lowercase())
            {
                return Err(format!("Invalid or duplicate package name: {raw}").into());
            }
            packages.push(Package {
                name: key.to_string(),
                kind: self.kind(&dir),
                submodule: modules.contains_key(&path),
                git: poly,
                path,
            });
        }
        if mode == Some(true) && packages.is_empty() {
            return Err("No workspace packages detected".into());
        }
        Ok(packages)
    }
}
