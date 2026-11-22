#!/usr/bin/env bash
#
# Fetch the local test box art.
#
# WHY A SCRIPT: the art is third-party copyrighted material used here purely as
# a local test asset, so it is deliberately NOT committed to the repository
# (see .gitignore). Before shipping anything, replace it with your own scans or
# a properly licensed source.
#
# Source: a 1200 DPI GameCube sleeve scan set on the Internet Archive
# ("pikmin_202610") - local evaluation only, not redistributable.
#
# Needs Pillow to convert/derive the textures:
#     python3 -m venv .venv && .venv/bin/pip install Pillow
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
out="$root/assets/textures/gamecube"
raw="${TMPDIR:-/tmp}/rust-coverflow-art"

item="pikmin_202610"
front="0000_thumbnail_GS-DOL-GPIJ-JPN_sleeve_front.jpg"

mkdir -p "$raw" "$out"

echo "==> downloading test scan to $raw"
curl -fsSL "https://archive.org/download/$item/$front" -o "$raw/front.jpg"

python=""
for candidate in "$root/.venv/bin/python" python3; do
    if command -v "$candidate" >/dev/null 2>&1 &&
        "$candidate" -c 'import PIL' >/dev/null 2>&1; then
        python="$candidate"
        break
    fi
done

if [ -z "$python" ]; then
    echo "error: Pillow is required to prepare the textures." >&2
    echo "       python3 -m venv .venv && .venv/bin/pip install Pillow" >&2
    exit 1
fi

echo "==> preparing textures in $out"
"$python" "$here/prepare_test_art.py" "$raw/front.jpg" "$out"
echo "==> done: $out"
