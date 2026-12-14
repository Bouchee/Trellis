"""Exercise the installed binary in isolated directories. Pass --compare PATH for reference parity."""
import argparse
import difflib
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=Path)
parser.add_argument("--compare", type=Path, help="Independent reference executable")
args = parser.parse_args()
native = [args.binary.resolve()]
repo = Path(__file__).resolve().parents[3]
bundle = json.loads(gzip.decompress((repo / "crates/trellis-core/assets/templates.json.gz").read_bytes()))
platforms = list(bundle["portable"]["platforms"])
env = {k: v for k, v in os.environ.items() if not k.startswith(("TRELLIS_", "GIT_"))}
env.update(CI="true", PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1", GIT_CONFIG_GLOBAL=os.devnull,
           GIT_CONFIG_NOSYSTEM="1", TRELLIS_PYTHON_CMD="python" if os.name == "nt" else "python3")


def run(cmd, root, *flags, ok=True):
    result = subprocess.run([*cmd, *flags], cwd=root, env=env, capture_output=True,
                            encoding="utf8", timeout=60)
    assert (result.returncode == 0) == ok, (flags, result.stdout, result.stderr)
    return result.stdout.strip()


def snapshot(root):
    result = {}
    for p in root.rglob("*"):
        if not p.is_file():
            continue
        key = p.relative_to(root).as_posix()
        data = p.read_text(encoding="utf8")
        if key == ".trellis/.developer":
            data = data.splitlines()[0]
        if key.endswith(".json"):
            try:
                data = json.dumps(json.loads(data), sort_keys=True, ensure_ascii=False)
            except json.JSONDecodeError:
                pass
        result[key] = data
    return result


def compare(a, b):
    assert a.keys() == b.keys(), sorted(a.keys() ^ b.keys())[:12]
    for key in a:
        if a[key] != b[key]:
            diff = list(difflib.unified_diff(a[key].splitlines(), b[key].splitlines()))
            raise AssertionError((key, "\n".join(diff[:15])[:900]))


def seed(root, kind):
    root.mkdir()
    if kind == "mono":
        (root / "package.json").write_text('{"workspaces":["packages/*"]}')
        for name, file, body in [("api", "Cargo.toml", '[package]\nname="api"\n'),
                                 ("web", "package.json", '{"name":"web"}')]:
            folder = root / "packages" / name
            folder.mkdir(parents=True)
            (folder / file).write_text(body)
    if kind == "frontend":
        (root / "package.json").write_text('{"dependencies":{"vue":"3"}}')
    if kind == "backend":
        (root / "requirements.txt").touch()


def scenario(base, kind, flags):
    env["TRELLIS_STATE_HOME"] = str(base / "device-state")
    root = base / "Rust 中文"
    seed(root, kind)
    options = ["init", "--yes", "--user", "alice", *flags]
    run(native, root, *options)
    receipt = json.loads((root / ".trellis/.template-hashes.json").read_text(encoding="utf8"))
    assert receipt["__version"] == 2
    for path, digest in receipt["hashes"].items():
        assert "\\" not in path
        raw = (root / path).read_bytes().replace(b"\r\n", b"\n")
        assert hashlib.sha256(raw).hexdigest() == digest, path
    if kind == "default" and (root / ".trellis/.format-version").exists():
        assert (root / ".codex/hooks.json").is_file()
        assert not any((root / name).exists() for name in (".claude", ".factory", ".pi", ".cursor"))
    initial = snapshot(root)
    if args.compare:
        ref = base / "reference"
        seed(ref, kind)
        run([args.compare.resolve()], ref, *options)
        compare(snapshot(ref), initial)
    run(native, root, *options)
    compare(initial, snapshot(root))
    if kind == "mono":
        assert (root / ".trellis/spec/api/backend/index.md").exists()
        assert (root / ".trellis/spec/web/frontend/index.md").exists()
    if kind == "empty":
        assert run(native, root, "developer", "get") == "alice"
        assert json.loads(run(native, root, "task", "list", "--json"))["tasks"][0]["id"] == "00-bootstrap-guidelines"
        assert json.loads(run(native, root, "context", "--mode", "default", "--json"))["developer"] == "alice"
        run(native, root, "session", "add", "--title", "Ready", "--no-commit")
        instructions = root / "AGENTS.md"
        custom = "Keep above\n" + instructions.read_text(encoding="utf8") + "\nKeep below"
        instructions.write_text(custom, encoding="utf8")
        run(native, root, *options, "--force")
        assert instructions.read_text(encoding="utf8") == custom
        state = Path(run(native, root, "local-state"))
        if (root / ".trellis/.format-version").exists():
            assert state.parent == base / "device-state"
            assert not (root / ".trellis/.developer").exists()
            assert not (root / ".trellis/.runtime").exists()
        (state / ".developer").unlink()
        run(native, root, "init", "--codex", "--yes", "--user", "Bob Smith")
        assert (root / ".trellis/tasks/00-join-bob-smith/task.json").is_file()
        assert "Ready" in (root / ".trellis/workspace/alice/journal-1.md").read_text(encoding="utf8")
    print("PASS", kind, flags, len(initial), flush=True)


for kind, flags in [("empty", ["--codex"]), ("frontend", ["--codex"]),
                    ("backend", ["--codex"]), ("mono", ["--codex", "--monorepo"]),
                    ("default", []), ("shared", ["--codex", "--droid"])] + [
                        ("platform", ["--" + key]) for key in platforms if key != "codex"]:
    with tempfile.TemporaryDirectory(prefix="trellis-project-") as tmp:
        scenario(Path(tmp), kind, flags)

with tempfile.TemporaryDirectory(prefix="trellis-guard-") as tmp:
    root = Path(tmp)
    (root / "AGENTS.md").write_text("my instructions")
    (root / ".gitattributes").write_text("*.txt text")
    run(native, root, "init", "--yes", "--codex", "--user", "../outside", ok=False)
    assert not (root / ".trellis").exists()
    run(native, root, "init", "--yes", "--codex", "--user", "alice")
    assert (root / "AGENTS.md").read_text() == "my instructions"
    assert (root / ".gitattributes").read_text(encoding="utf8").startswith("*.txt text\n")
    assert "AGENTS.md" not in json.loads((root / ".trellis/.template-hashes.json").read_text())["hashes"]
    print("PASS ownership and invalid developer")

with tempfile.TemporaryDirectory(prefix="trellis-link-") as tmp:
    root = Path(tmp) / "project"
    root.mkdir()
    outside = Path(tmp) / "outside"
    outside.mkdir()
    try:
        (root / ".codex").symlink_to(outside, target_is_directory=True)
    except OSError:
        if os.name != "nt":
            raise
        print("SKIP symlink creation unavailable on Windows")
    else:
        run(native, root, "init", "--yes", "--codex", "--user", "alice", ok=False)
        assert not (root / ".trellis").exists()
        assert not list(outside.iterdir())
        print("PASS linked target rejected")
