# Web

The same app built for the browser, published to GitHub Pages:

**<https://abgier-avraha.github.io/rust-coverflow/>**

```bash
rustup target add wasm32-unknown-unknown            # once
scripts/build-wasm.sh                               # -> web/dist/
python3 -m http.server --directory web/dist 8080    # then http://localhost:8080/
```

`scripts/build-wasm.sh` does the three jobs: the wasm build, `wasm-bindgen` (which writes
the JavaScript that starts it), and the artwork. It checks the `wasm-bindgen` CLI against
the version in `Cargo.lock` and says what to install if the two differ, and it runs
`wasm-opt` when that is on the `PATH` — leaving the file as `wasm-bindgen` wrote it when it
is not.

It builds with `--features demo`, which is what fills the shelf: a page has no `settings.json`
beside it to scan, so the built-in list in `library.rs` is the one it can show.

`.github/workflows/pages.yml` runs that script on every push to `main` and publishes what
it makes, so the URL above is whatever `main` is. The one-time setup is
**Settings → Pages → Build and deployment → Source: GitHub Actions**.

## What a first load costs

The first load is heavy — about 83 MB, which is 45 MB of artwork (20 MB of it the input
prompt sets) and a 38 MB wasm — because the whole library ships with it. The `webgl2`
feature is on, so a browser without WebGPU — Firefox, and Safari's older releases — still
draws it.

---

[← Back to the README](../README.md)