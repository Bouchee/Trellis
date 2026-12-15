"""Use the packaged Python baseline, never a developer's Trellis workspace."""
import gzip
import json
from pathlib import Path


def install_legacy(root):
    bundle = Path(__file__).resolve().parents[2] / "trellis-core/assets/legacy-templates.json.gz"
    data = json.loads(gzip.decompress(bundle.read_bytes()))
    for name, (index, _) in data["python3"]["projects"]["fullstack"].items():
        if name == ".trellis/workflow.md" or name.startswith(".trellis/scripts/"):
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(data["strings"][index], encoding="utf-8")
