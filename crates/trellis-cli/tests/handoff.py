"""Generate anonymous legacy fixtures and cross the CLI boundary both ways."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

native = [Path(sys.argv[1]).resolve()]
repo = Path(__file__).resolve().parents[3]
env = {k: v for k, v in os.environ.items() if not k.startswith(("TRELLIS_", "GIT_"))}
env.update(CI="true", NO_COLOR="1", PYTHONDONTWRITEBYTECODE="1",
           GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
           TRELLIS_PYTHON_CMD="python" if os.name == "nt" else "python3")


def run(cmd, *args):
    p = subprocess.run([*cmd, *args], cwd=root, env=env, capture_output=True, encoding="utf8", timeout=60)
    assert p.returncode == 0, (args, p.stdout, p.stderr)
    return p.stdout


with tempfile.TemporaryDirectory() as tmp:
    stub = Path(tmp) / "offline.cjs"
    stub.write_text("global.fetch=async()=>({ok:false});")
    node = ["node", "--require", stub, repo / "packages/cli/bin/trellis.js"]
    for i, (first, second) in enumerate([(node, native), (native, node)]):
        root = Path(tmp) / f"case {i}"
        root.mkdir()
        run(first, "init", "--yes", "--codex", "--cursor", "--user", "alice")
        base = root / ".trellis"
        target = base / "workflow.md"
        receipt = base / ".template-hashes.json"
        original = target.read_bytes()
        if "--published" in sys.argv:
            # A downstream fork and npm can share a version but ship different templates.
            project = root
            root = Path(tmp) / f"recipient {i}"
            root.mkdir()
            run(second, "init", "--yes", "--codex", "--cursor", "--user", "alice")
            original = (root / ".trellis/workflow.md").read_bytes()
            root = project
        identity = (base / ".developer").read_bytes()
        journal = base / "workspace/alice/journal-1.md"
        journal.write_bytes(b"# Personal notes")
        old = b"old managed workflow\n"
        target.write_bytes(old)
        doc = json.loads(receipt.read_bytes())
        doc["hashes"][".trellis/workflow.md"] = hashlib.sha256(old).hexdigest()
        receipt.write_text(json.dumps(doc))
        (base / ".version").write_bytes(b"0.6.16")
        assert ".trellis/workflow.md" in run(second, "update", "--dry-run")
        run(second, "update", "--force")
        assert target.read_bytes().replace(b"\r\n", b"\n") == original.replace(b"\r\n", b"\n")
        assert "Already up to date!" in run(second, "update", "--dry-run")
        if "--published" not in sys.argv:
            assert "Already up to date!" in run(first, "update", "--dry-run")
        else:
            check = run(first, "update", "--dry-run")
            assert "modified .trellis/workflow.md" not in check and "? .trellis/workflow.md" not in check
        assert journal.read_bytes() == b"# Personal notes"
        assert (base / ".developer").read_bytes() == identity
        assert json.loads(receipt.read_bytes())["hashes"][".trellis/workflow.md"] == hashlib.sha256(
            original.replace(b"\r\n", b"\n")).hexdigest()
        print("PASS", first[0], "to", second[0])
