#!/usr/bin/env bash
#
# Build the web demo: the app as WebAssembly, the JavaScript that starts it, and the
# artwork beside it, in one folder that can be served as it stands.
#
#   scripts/build-wasm.sh [output dir]        default: web/dist
#
# Three steps, because a Bevy app on the web is three things:
#
#   1. `cargo build --target wasm32-unknown-unknown`. Needs the target — one-time,
#      `rustup target add wasm32-unknown-unknown` — and needs `getrandom` told which
#      backend to use in a browser; that is a feature in Cargo.toml and a cfg in
#      .cargo/config.toml, both with notes.
#   2. `wasm-bindgen`, which writes the .js that starts the app and trims the wasm.
#      Its version has to match the wasm-bindgen the build resolved, so this checks
#      rather than assumes, and says what to install if it does not.
#   3. The assets, copied in whole. Bevy fetches them as `assets/...` *relative to the
#      page*, so they have to sit beside index.html — which also means a demo served
#      from a subpath (`user.github.io/repo/`) finds them without being told.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${1:-$root/web/dist}"
target="wasm32-unknown-unknown"
name="rust-coverflow"

cd "$root"

version="$(grep -A 1 '^name = "wasm-bindgen"$' Cargo.lock | awk 'NR==2 {print $3}' | tr -d '"')"
if [ -z "$version" ]; then
  echo "could not read wasm-bindgen's version out of Cargo.lock" >&2
  exit 1
fi

if ! command -v wasm-bindgen >/dev/null 2>&1; then
  echo "wasm-bindgen is not on PATH. The build resolved version $version:" >&2
  echo "  cargo install wasm-bindgen-cli --version $version" >&2
  exit 1
fi

have="$(wasm-bindgen --version | awk '{print $2}')"
if [ "$have" != "$version" ]; then
  echo "wasm-bindgen here is $have, but the build resolved $version:" >&2
  echo "  cargo install wasm-bindgen-cli --version $version --force" >&2
  exit 1
fi

echo "==> cargo build --release --target $target (with the demo shelf)"
# `--features demo`: the page has no settings file beside it, so the shelf it shows is
# the hardcoded list in `library.rs`. Without it the demo would open on an empty row.
#
# `strip = "debuginfo"` and not `symbols`: stripping everything removes the `target_features`
# custom section as well, and wasm-bindgen reads that to know which wasm features the module needs
# enabled — it warns, and then cannot be sure the thing it writes will instantiate in a browser.
# Debug info is the bulk of it either way: 74 MB unstripped, 45 MB with the symbols gone.
cargo build --release --target "$target" \
  --features demo \
  --config 'profile.release.lto="thin"' \
  --config 'profile.release.strip="debuginfo"'

echo "==> wasm-bindgen $version"
rm -rf "$out"
mkdir -p "$out"
wasm-bindgen "target/$target/release/$name.wasm" \
  --out-dir "$out" --out-name "$name" --target web --no-typescript

# Optional, and the step wasm-bindgen itself points at: it is what has the symbols off without
# losing the section above first. Not required — the demo works without it, just larger.
if command -v wasm-opt >/dev/null 2>&1; then
  echo "==> wasm-opt"
  wasm-opt -O2 "$out/${name}_bg.wasm" -o "$out/${name}_bg.wasm.opt"
  mv "$out/${name}_bg.wasm.opt" "$out/${name}_bg.wasm"
else
  echo "==> no wasm-opt on PATH, leaving the wasm as wasm-bindgen wrote it:"
  echo "    https://github.com/WebAssembly/binaryen/releases"
fi

echo "==> the assets and the page"
cp -r assets "$out/assets"
cp web/index.html "$out/index.html"

echo
echo "serve it:  python3 -m http.server --directory '$out' 8080"
echo "           then http://localhost:8080/"
echo "wasm:      $(du -h "$out/${name}_bg.wasm" | cut -f1)"
echo "altogether: $(du -sh "$out" | cut -f1)"
