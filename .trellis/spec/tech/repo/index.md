# Repository package map

Keep the keys in `.trellis/config.yaml` stable. Existing tasks retain their recorded package.

| Key | Path | Cargo package | Responsibility |
| --- | --- | --- | --- |
| cli | crates/trellis-cli | trellis-rs | Commands, Python integration tests and distribution |
| core | crates/trellis-core | trellis-core | Workspace behavior, embedded resources and maintenance examples |

The default package is `cli`. The docs-site entry describes a separate documentation checkout.
Use `trellis context --mode packages` to check routing.
Use `cargo metadata --no-deps --format-version 1` to check crate paths.
The [asset guide](../../../../crates/trellis-core/assets/README.md) describes regeneration and compatibility.
