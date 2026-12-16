//! Explicit opt-in tools for comparisons with the original Python implementation.
use flate2::read::GzDecoder;
use serde_json::Value;
use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

pub fn install(root: &Path) {
    let bytes = include_bytes!("../../../trellis-core/assets/legacy-templates.json.gz");
    let data: Value = serde_json::from_reader(GzDecoder::new(&bytes[..])).unwrap();
    for (name, entry) in data["python3"]["projects"]["fullstack"]
        .as_object()
        .unwrap()
    {
        if name == ".trellis/workflow.md" || name.starts_with(".trellis/scripts/") {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let body = data["strings"][entry[0].as_u64().unwrap() as usize]
                .as_str()
                .unwrap();
            fs::write(path, body).unwrap();
        }
    }
}

pub fn python() -> OsString {
    env::var_os("TRELLIS_PYTHON")
        .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into())
}

fn executable(key: &str) -> PathBuf {
    let path = env::var_os(key).unwrap_or_else(|| panic!("Set {key} to an independent executable"));
    let path = fs::canonicalize(path).unwrap_or_else(|e| panic!("Invalid {key}: {e}"));
    assert!(path.is_file(), "{key} must identify a file");
    path
}

pub fn binary() -> PathBuf {
    executable("TRELLIS_LEGACY_BIN")
}

pub fn reference() -> PathBuf {
    let path = executable("TRELLIS_REFERENCE_BIN");
    let candidate = binary();
    assert!(
        path != candidate && fs::read(&path).unwrap() != fs::read(candidate).unwrap(),
        "Reference must not be a copy of the test executable"
    );
    path
}
