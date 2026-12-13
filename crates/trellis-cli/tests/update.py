"""Black-box update preview tests. No real workspace or registry access."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=Path)
parser.add_argument("--compare", action="store_true")
args = parser.parse_args()
binary = args.binary.resolve()
cli = Path(__file__).resolve().parents[3] / "packages/cli/bin/trellis.js"
env = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "TRELLIS_"))}
env.update(CI="true", NO_COLOR="1", GIT_OPTIONAL_LOCKS="0", GIT_CONFIG_GLOBAL=os.devnull,
           GIT_CONFIG_NOSYSTEM="1", TRELLIS_PYTHON_CMD="python" if os.name == "nt" else "python3")


def snapshot(root):
    tree = {}
    for p in root.rglob("*"):
        stat = p.lstat()
        body = os.readlink(p) if p.is_symlink() else p.read_bytes() if p.is_file() else None
        tree[p.relative_to(root)] = (stat.st_mode, stat.st_mtime_ns, body)
    status = subprocess.check_output(["git", "status", "--porcelain"], cwd=root, env=env)
    return tree, status


def run(root, *cmd, ok=True):
    result = subprocess.run(cmd, cwd=root, env=env, capture_output=True, encoding="utf8", timeout=60)
    assert (result.returncode == 0) == ok, (cmd, result.stdout, result.stderr)
    return result.stdout + result.stderr


def preview(root, *flags, ok=True, compare=False):
    before = snapshot(root)
    cmd = [binary, "update", "--dry-run", *flags]
    output = run(root, *cmd, ok=ok)
    assert snapshot(root) == before
    assert run(root, *cmd, ok=ok) == output
    assert snapshot(root) == before
    if compare and args.compare:
        with tempfile.TemporaryDirectory() as tmp:
            clone = shutil.copytree(root, Path(tmp) / "project")
            stub = Path(tmp) / "offline.cjs"
            stub.write_text("global.fetch = async () => ({ok:false});")
            original = run(clone, "node", "--require", stub, cli, "update", "--dry-run", *flags)
            keys = {"+": "new", "↑": "auto", "?": "modified", "✕": "deleted"}
            expected = {(keys[k], p) for k, p in re.findall(r"^    ([+↑?✕]) (.+)$", original, re.M)}
            actual = set(re.findall(r"^(new|auto|modified|deleted) (.+?) \[", output, re.M))
            assert actual == expected, (actual ^ expected, original, output)
            assert ("Already up to date!" in original) == ("Already up to date!" in output), (original, output)
    return output


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "项目 with spaces"
    root.mkdir()
    run(root, "git", "init", "-q")
    assert "not initialized" in preview(root, compare=True)
    run(root, binary, "init", "--codex", "--cursor", "--yes", "--user", "alice")
    state = snapshot(root)
    assert "--dry-run" in run(root, binary, "update", ok=False)
    assert snapshot(root) == state
    clean = preview(root, compare=True)
    assert "Already up to date!" in clean and "0 hash repairs" in clean, clean
    if os.name != "nt":
        root.chmod(0o555)
        try:
            assert preview(root) == clean
        finally:
            root.chmod(0o755)
    base = root / ".trellis"
    receipt = base / ".template-hashes.json"
    data = json.loads(receipt.read_bytes())
    version = base / ".version"
    current = version.read_text()
    version.write_text("0.6.16")
    assert "0.6.16 ->" in preview(root, compare=True)
    assert version.read_text() == "0.6.16"
    version.write_text(current)
    retired = root / ".codex/agents/trellis-reviewer.toml"
    retired.write_bytes(b"user customization")
    assert "safe-file-delete .codex/agents/trellis-reviewer.toml -> - [skip-modified]" in preview(root, "--force")
    retired.unlink()
    agent = root / ".codex/agents/trellis-check.toml"
    original = agent.read_bytes()
    lines = original.splitlines(keepends=True)
    at = next(i for i, line in enumerate(lines) if line.startswith(b"sandbox_mode"))
    lines.insert(at + 1, b'model = "local-model"\n')
    agent.write_bytes(b"".join(lines))
    assert "Already up to date!" in preview(root, compare=True)
    agent.write_bytes(original)
    agents = root / "AGENTS.md"
    agents.write_bytes(b"Local instructions\n" + agents.read_bytes())
    assert "Already up to date!" in preview(root)
    workflow = base / "workflow.md"
    workflow.write_bytes(b"edited")
    script = ".trellis/scripts/task.py"
    (root / script).write_bytes(b"old\r\n")
    data["hashes"][script] = hashlib.sha256(b"old\n").hexdigest()
    (base / "scripts/get_context.py").unlink()
    (base / ".gitignore").unlink()
    receipt.write_text(json.dumps(data))
    changes = preview(root, compare=True)
    for entry in ["new .trellis/.gitignore", "deleted .trellis/scripts/get_context.py",
                  "auto " + script, "modified .trellis/workflow.md [confirm]"]:
        assert entry in changes, changes
    for flags, action in [(["-s"], "skip"), (["-n"], "create .new"), (["-f", "-s"], "overwrite")]:
        assert f"modified .trellis/workflow.md [{action}]" in preview(root, *flags)
    config = base / "config.yaml"
    config.write_bytes(config.read_bytes() + b"\nupdate:\n  skip:\n    - .trellis/scripts/\n")
    assert "skip " + script in preview(root, compare=True)
    version.write_text("0.6.17-beta.10")
    assert "blocked" not in preview(root)
    version.write_text("99.0.0")
    assert "blocked" in preview(root)
    assert "skip " + script in preview(root, "--allow-downgrade")
    version.unlink()
    assert "unknown" in preview(root)
    version.write_text("0.4.0")
    old = root / ".factory/droids/check.md"
    old.parent.mkdir(parents=True)
    old.write_bytes(b"local")
    assert "requires --migrate" in preview(root)
    migrating = preview(root, "--migrate")
    assert "auto " + script in migrating and "trellis-check.md [confirm]" in migrating, migrating
    old.with_name("trellis-check.md").write_bytes(b"collision")
    assert "trellis-check.md [conflict]" in preview(root, "--migrate", "--force")
    version.write_text(current)
    config.write_bytes(b"{}")
    for raw in [b"broken", b"{}", b'{"workflow.md":"old"}', None]:
        if raw is None:
            receipt.unlink()
        else:
            receipt.write_bytes(raw)
        assert "modified .trellis/workflow.md" in preview(root)
    workflow.unlink()
    outside = Path(tmp) / "outside"
    outside.write_text("outside")
    try:
        workflow.symlink_to(outside)
    except OSError:
        if os.name != "nt":
            raise
        (Path(tmp) / "other").mkdir()
        run(root, "pwsh", "-NoProfile", "-Command",
            "New-Item -ItemType Junction -Path link -Target (Resolve-Path ../other).Path | Out-Null")
        # Windows junctions are directories. Test one at an update-owned path.
        (base / "scripts").rename(base / "saved")
        (root / "link").rename(base / "scripts")
    assert "Refusing" in preview(root, ok=False)
    assert outside.read_text() == "outside"
print("Read-only update preview passed", "(Node comparison)" if args.compare else "")
