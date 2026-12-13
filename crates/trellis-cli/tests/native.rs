use serde_json::{json, Value};
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn native_commands_from_unicode_subdirectory() -> std::io::Result<()> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("Trellis 测试 {} {stamp}", std::process::id()));
    fs::create_dir(&root)?;
    let nested = root.join("项目 A/src");
    fs::create_dir_all(&nested)?;
    let dir = root.join(".trellis/tasks/12-13-demo");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("task.json"),
        json!({"title":"中文标题","assignee":"dev","status":"planning"}).to_string(),
    )?;
    fs::write(root.join(".trellis/.developer"), "name=dev\r\n")?;
    for args in [
        &["task", "list", "--mine", "--json"][..],
        &["context", "--json"][..],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_trellis-rs"))
            .current_dir(&nested)
            .env_remove("TRELLIS_DEVELOPER")
            .args(args)
            .output()?;
        assert!(result.status.success(), "{result:?}");
        let data: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(data["tasks"][0]["dir"], ".trellis/tasks/12-13-demo");
        assert_eq!(data["tasks"][0]["title"], "中文标题");
        if args[0] == "context" {
            assert_eq!(data["developer"], "dev");
        }
    }
    fs::remove_dir_all(root)
}
