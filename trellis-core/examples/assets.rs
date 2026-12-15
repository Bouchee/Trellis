//! Compile named template sources into the compact tables embedded by trellis-core.
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env, fs,
    io::{Read, Write},
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn unpack(path: &Path) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    GzDecoder::new(fs::File::open(path)?).read_to_end(&mut data)?;
    Ok(data)
}
fn load(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn fingerprints(legacy: &Value) -> (Value, Value, Value) {
    let mut scripts = json!({});
    let mut workflows = vec![];
    let digest = |entry: &Value| {
        let body = legacy["strings"][entry[0].as_u64().unwrap() as usize]
            .as_str()
            .unwrap();
        format!("{:x}", Sha256::digest(body.replace("\r\n", "\n")))
    };
    for host in ["python", "python3"] {
        let project = &legacy[host]["projects"]["fullstack"];
        workflows.push(digest(&project[".trellis/workflow.md"]));
        for files in
            std::iter::once(project).chain(legacy[host]["platforms"].as_object().unwrap().values())
        {
            for (path, entry) in files.as_object().unwrap() {
                if path.ends_with(".py") && entry[1] == true {
                    let hash = json!(digest(entry));
                    let hashes = scripts
                        .as_object_mut()
                        .unwrap()
                        .entry(path)
                        .or_insert(json!([]))
                        .as_array_mut()
                        .unwrap();
                    if !hashes.contains(&hash) {
                        hashes.push(hash);
                    }
                }
            }
        }
    }
    (
        json!(digest(
            &legacy["python3"]["projects"]["fullstack"][".trellis/.gitignore"]
        )),
        scripts,
        json!(workflows),
    )
}

fn compile(root: &Path) -> Result<[(String, Vec<u8>); 2]> {
    let src = root.join("source");
    let mut templates = load(&src.join("templates.json"))?;
    let mut update = load(&src.join("update.json"))?;
    let versions = load(&root.join("versions.json"))?;
    let frozen: Value = serde_json::from_slice(&unpack(&root.join("legacy-templates.json.gz"))?)?;
    let (ignore, mut scripts, workflows) = fingerprints(&frozen);
    // The frozen test fixture differs from the published v0.6.17 scripts.
    let released: HashMap<String, String> =
        serde_json::from_slice(&fs::read(src.join("v0.6.17-scripts.json"))?)?;
    for (path, digest) in released {
        let known = scripts[&path]
            .as_array_mut()
            .ok_or_else(|| format!("Unknown legacy script: {path}"))?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("Invalid SHA-256 for {path}").into());
        }
        if !known.contains(&json!(digest)) {
            known.push(json!(digest));
        }
    }
    // Verify the vendored workflow against its release digest. Frozen workflows only identify migration inputs.
    let current = fs::read_to_string(root.join("pstack-ste.md"))?;
    let digest = Sha256::digest(current.replace("\r\n", "\n"));
    let source = versions["workflow_source"]
        .as_str()
        .and_then(|s| s.strip_prefix("trellis-workflows@"))
        .ok_or("Invalid workflow source")?;
    let workflow = versions["workflow"].as_str().ok_or("Missing workflow")?;
    let (name, version) = workflow.split_once('@').ok_or("Invalid workflow")?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        || semver::Version::parse(version).is_err()
        || versions["format"].as_u64().unwrap_or(0) == 0
        || source.len() != 40
        || !source.bytes().all(|c| b"0123456789abcdef".contains(&c))
        || versions["workflow_sha256"] != format!("{digest:x}")
    {
        return Err("Invalid workflow provenance or format".into());
    }
    let mut ids = HashMap::new();
    let mut bodies = vec![];
    let paths: Vec<String> = serde_json::from_slice(&fs::read(src.join("bodies.json"))?)?;
    for path in paths {
        let body = match path.as_str() {
            "@legacy" => "0.6.17".to_owned(),
            "@format" => versions["format"].to_string(),
            "@workflow" => workflow.to_owned(),
            "@cli" => String::new(),
            _ => {
                if !Path::new(&path)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("Invalid template path".into());
                }
                let body = fs::read_to_string(src.join(&path))?;
                if [
                    "trelliscommon/",
                    ".trellis/scripts/",
                    "PYTHON_CMD",
                    "node -p ",
                    "node -e ",
                    "npx ",
                ]
                .iter()
                .any(|s| body.contains(s))
                    || body.lines().any(|s| {
                        (s.contains("python ") || s.contains("python3 "))
                            && (s.contains(".py") || s.contains("/hooks/"))
                    })
                {
                    return Err(format!("Nonportable template {path}").into());
                }
                body
            }
        };
        if ids.insert(path, bodies.len()).is_some() {
            return Err("Duplicate template path".into());
        }
        bodies.push(body);
    }
    let mut portable = templates
        .as_object_mut()
        .ok_or("Expected template object")?
        .remove("portable")
        .ok_or("Missing portable templates")?;
    for registry in [
        &portable["platforms"],
        &update["platforms"],
        &update["dirs"],
    ] {
        let map = registry.as_object().ok_or("Missing platform registry")?;
        let hosts = trellis_core::project::PLATFORMS;
        if map.len() != hosts.len() || hosts.iter().any(|name| !map.contains_key(*name)) {
            return Err("Platform registry differs from supported hosts".into());
        }
    }
    for groups in portable
        .as_object_mut()
        .ok_or("Invalid portable groups")?
        .values_mut()
        .chain(std::iter::once(&mut update["platforms"]))
    {
        for group in groups
            .as_object_mut()
            .ok_or("Invalid platform map")?
            .values_mut()
        {
            for entry in group
                .as_object_mut()
                .ok_or("Invalid file map")?
                .values_mut()
            {
                if entry.as_array().map(Vec::len) != Some(2) || !entry[1].is_boolean() {
                    return Err("Expected [source, managed]".into());
                }
                let key = entry[0].as_str().ok_or("Expected a named template")?;
                let id = ids
                    .get(key)
                    .ok_or_else(|| format!("Unknown template {key}"))?;
                entry[0] = json!(id);
            }
        }
    }
    templates["versions"] = versions;
    templates["legacyIgnore"] = ignore;
    templates["legacyScripts"] = scripts;
    templates["legacyWorkflows"] = workflows;
    templates["portable"] = portable;
    templates["strings"] = json!(bodies);
    Ok([
        ("templates".into(), serde_json::to_vec(&templates)?),
        ("update".into(), serde_json::to_vec(&update)?),
    ])
}
fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let check = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [opt] if opt == "--check" => true,
        _ => return Err("Usage: assets [--check]".into()),
    };
    for (name, bytes) in compile(&root)? {
        let path = root.join(format!("{name}.json.gz"));
        println!("{name} {:x}", Sha256::digest(&bytes));
        if check {
            if unpack(&path)? != bytes {
                return Err(format!("Stale {name} bundle").into());
            }
        } else {
            let mut out = GzEncoder::new(Vec::new(), Compression::best());
            out.write_all(&bytes)?;
            let mut file = tempfile::NamedTempFile::new_in(&root)?;
            file.write_all(&out.finish()?)?;
            if let Ok(meta) = path.metadata() {
                file.as_file().set_permissions(meta.permissions())?;
            }
            file.persist(path)?;
        }
    }
    Ok(())
}
