# Box CLI

This directory is reserved for a possible command-line client. When it has
its first command, add `apps/cli` to the [Cargo workspace](../../Cargo.toml).
Read input and write output here. Call [`box-core`](../../crates/core/src/lib.rs)
directly so the CLI can run without a window or a macOS SDK.
