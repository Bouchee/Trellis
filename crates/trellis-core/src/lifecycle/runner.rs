//! Run opt-in project hooks without depending on the legacy Python runtime.
use super::*;
use std::{
    io::{Read, Seek},
    process::Stdio,
    time::{Duration, Instant},
};

pub(super) fn run(root: &Path, path: &Path, command: &str, timeout: Duration) -> Result<()> {
    #[cfg(windows)]
    let mut shell = {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/D", "/S", "/C"]);
        cmd
    };
    #[cfg(unix)]
    let mut shell = {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").process_group(0);
        cmd
    };
    let mut log = tempfile::tempfile()?;
    let mut child = shell
        .arg(command)
        .current_dir(root)
        .env("TASK_JSON_PATH", path)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if start.elapsed() >= timeout {
            #[cfg(windows)]
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .output();
            #[cfg(unix)]
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", child.id())])
                .output();
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    log.rewind()?;
    let mut bytes = Vec::new();
    log.take(2001).read_to_end(&mut bytes)?;
    if !bytes.is_empty() {
        eprintln!(
            "{}{}",
            String::from_utf8_lossy(&bytes[..bytes.len().min(2000)]),
            if bytes.len() > 2000 { "…" } else { "" }
        );
    }
    let status = status.ok_or("timeout")?;
    if !status.success() {
        return Err(status.to_string().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_is_bounded() -> Result<()> {
        let root = tempfile::tempdir()?;
        let cmd = if cfg!(windows) {
            "ping -n 6 127.0.0.1"
        } else {
            "sleep 6"
        };
        let start = Instant::now();
        let error = run(root.path(), root.path(), cmd, Duration::from_millis(150)).unwrap_err();
        assert!(error.to_string().contains("timeout"));
        assert!(start.elapsed() < Duration::from_secs(5));
        Ok(())
    }
}
