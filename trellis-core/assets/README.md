# Native resource maintenance

The native registries cover Claude Code, Codex, Factory Droid, Pi and Google Antigravity. Keep the platform keys in sync with `project::PLATFORMS`. The frozen legacy fixtures retain historical data for migration tests.

The Rust CLI embeds `templates.json.gz` and `update.json.gz`. Normal builds read these files directly.
Run these commands from the repository root after editing a template.

```sh
cargo run --locked --example assets
cargo run --locked --example assets -- --check
```

The first command writes both bundles. The second compares the decompressed bytes without writing files.
A different compressor can produce different gzip headers for the same content.

## Editing a template

1. Find the destination path under `portable` in [templates.json](source/templates.json).
2. Read its pair of source filename and management flag. Multiple platforms can share a file.
3. Edit the file relative to `source/`. For a platform-specific variant, add a file and append its name to [bodies.json](source/bodies.json).
4. Keep the initialization and [update](source/update.json) maps consistent. Preserve intentional differences in file ownership.
5. Regenerate the bundles. Check fresh initialization, an existing workspace and local edits with the Python tests in `trellis-cli/tests/`.

The position in the body list determines the numeric ID. The four reserved entries preserve the historical version slot, format, workflow and CLI placeholder.
The CLI fills its own version at runtime. The workflow source and digest are in [versions.json](versions.json).
The generator checks the source digest against the [vendored workflow](pstack-ste.md) from the recorded source commit with LF line endings. Frozen workflow digests identify migration inputs only.
The managed files include host-specific scripts and examples. Keep their bytes and line endings intact.

## Compatibility inputs

The native sources were extracted from commit `13bed45cf2235abae1a05505d2bb4f160181111f`.
The two frozen 0.6.17 archives supply historical migration fingerprints and legacy test inputs.
Keep them independent of edits to the native sources. Their decompressed SHA-256 values are listed below.

| Archive | SHA-256 |
| --- | --- |
| legacy-templates.json.gz | 39cd65f7bda476ccef40695a2dd7f6e06a4c11fad4bff84bc846f3d5042e1778 |
| legacy-update.json.gz | 4aec6dca1ff99a77f71b1de19951d933aff22c111f025791445374f2192eb08a |

The file [v0.6.17-scripts.json](source/v0.6.17-scripts.json) adds SHA-256 values for seven paths that differ from the frozen fixtures.
Use the files at the listed paths in commit `833a5846d18ad7a5ccd8c41c876d89cc936f5fd9` (tag `v0.6.17`). Normalize CRLF to LF before hashing.
The compiler accepts only paths in the frozen script inventory. Migration still requires a matching local receipt.
