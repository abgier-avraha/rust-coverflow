# Tests

```bash
cargo test-host   # 123 tests, against the host target
cargo lint        # clippy
cargo fmt
```

`tests.rs` holds the tests for the whole crate, so that a test can see anything: the case
geometry, the coverflow layout and how much of it fits a window, the camera, the action
row's four states and its focus order, the scrim, the icons, drag and stick maths,
frame-rate independence, asset lookup, the settings file and its schema, the scanner and its
title-id readers, the shelf the demo and the scan build from it, the blank cover, the backdrop's
shader, which family a pad belongs to, and the pad's own key, axis and hat tables — the last of
those being the part of `pad.rs` that a phone would otherwise be the only way to check.

`cargo test-host` runs them against the host target, because the executable the default
target builds cannot be run as a test harness — the alias in `.cargo/config.toml` passes
`--target x86_64-unknown-linux-gnu`.

---

[← Back to the README](../README.md)