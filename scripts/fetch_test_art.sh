#!/usr/bin/env bash
#
# Fetch the local test box art: twelve American GameCube releases, one flattened
# box scan each, composed into the wrap-around textures the launcher uses.
#
# WHY A SCRIPT: the art is third-party copyrighted material used here purely as a
# test asset. It is committed anyway, deliberately, so that a clone has something
# to render; this script is how it was made, and how to remake or replace it.
# Before shipping anything, replace it with your own scans or a properly licensed
# source.
#
# Source: the Internet Archive "…-gc-hiresscans" uploads, which store each case
# photographed flat with front, spine and back side by side. Local evaluation
# only, not redistributable.
#
# Needs Pillow and numpy:
#     python3 -m venv .venv && .venv/bin/pip install Pillow numpy
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
out=""
raw=""

# slug:internet-archive-item, one flattened box scan each. The slug names the
# folder the composed wrap ends up in, and must match the console's library in
# src/library.rs.
items=()

case "${1:-gamecube}" in
gamecube)
    out="$root/assets/textures/gamecube"
    raw="${TMPDIR:-/tmp}/rust-coverflow-scans"
    items=(
        "star-fox-adventures:star-fox-adventures-gc-hiresscans"
        "sonic-adventure-dx:sonic-adventure-dx-directors-cut-gc-hiresscans"
        "sonic-mega-collection:sonic-mega-collection-gc-hiresscans"
        "donkey-konga-2:donkey-konga-2-gc-hiresscans"
        "spyro-a-heros-tail:spyro-a-heros-tail-gc-hiresscans"
        "second-sight:second-sight-gc-hiresscans"
        "shrek-2:shrek-2-gc-hiresscans"
        "beyblade-vforce:beyblade-vforce-super-tournament-battle-gc-hiresscans"
        "nba-2k2:nba-2k2-gc-hiresscans"
        "fifa-soccer-2004:fifa-soccer-2004-gc-hiresscans"
        "tiger-woods-2003:tiger-woods-pga-tour-2003-gc-hiresscans"
        "nascar-thunder-2003:nascar-thunder-2003-gc-hiresscans"
    )
    ;;
ps2)
    # The same uploader's "…-ps2-hiresscans" sets, which store a case the same
    # way: flattened, front, spine and back side by side in one "…Box.jpg". Only
    # the items differ from the GameCube's, and the panels come out at the same
    # proportions — a PlayStation 2 case is a DVD case, the same 135 x 190 mm as
    # a GameCube's.
    out="$root/assets/textures/ps2"
    raw="${TMPDIR:-/tmp}/rust-coverflow-ps2-scans"
    items=(
        "gran-turismo-3-a-spec:gran-turismo-3-a-spec-ps2-hiresscans"
        "gran-turismo-4:gran-turismo-4-ps2-hiresscans"
        "tony-hawks-pro-skater-4:tony-hawks-pro-skater-4-ps2-hiresscans"
        "tony-hawks-underground:tony-hawks-underground-ps2-hiresscans"
        "time-splitters:time-splitters-ps2-hiresscans"
        "dragon-ball-z-sagas:dragon-ball-z-sagas-ps2-hiresscans"
        "pac-man-world-2:pac-man-world-2-ps2-hiresscans"
        "summoner:summoner-ps2-hiresscans"
        "tom-clancys-ghost-recon-2:tom-clancys-ghost-recon-2-ps2-hiresscans"
        "front-mission-4:front-mission-4-ps2-hiresscans"
        "athens-2004:athens-2004-ps2-hiresscans"
        "hot-wheels-stunt-track-challenge:hot-wheels-stunt-track-challenge-ps2-hiresscans"
    )
    ;;
*)
    echo "error: unknown console '$1' — expected 'gamecube' or 'ps2'" >&2
    exit 2
    ;;
esac

mkdir -p "$raw" "$out"

# Find the flattened box scan inside an item, whatever the uploader called it.
box_scan() {
    curl -fsSL "https://archive.org/metadata/$1" | python3 -c '
import json, sys
for entry in json.load(sys.stdin).get("files", []):
    name = entry["name"]
    if name.lower().endswith("box.jpg"):
        print(name)
        break
'
}

for pair in "${items[@]}"; do
    slug="${pair%%:*}"
    item="${pair#*:}"

    if [ -s "$raw/$slug.jpg" ]; then
        echo "==> $slug: already downloaded"
        continue
    fi

    echo "==> $slug: fetching the box scan from $item"
    name="$(box_scan "$item")"
    if [ -z "$name" ]; then
        echo "error: no '...Box.jpg' in $item" >&2
        exit 1
    fi
    # The file names contain spaces, so quote them for the URL.
    url="https://archive.org/download/$item/$(python3 -c 'import urllib.parse,sys; print(urllib.parse.quote(sys.argv[1]))' "$name")"
    curl -fsSL "$url" -o "$raw/$slug.jpg"
done

python=""
for candidate in "$root/.venv/bin/python" python3; do
    if command -v "$candidate" >/dev/null 2>&1 &&
        "$candidate" -c 'import PIL, numpy' >/dev/null 2>&1; then
        python="$candidate"
        break
    fi
done

if [ -z "$python" ]; then
    echo "error: Pillow and numpy are required to prepare the textures." >&2
    echo "       python3 -m venv .venv && .venv/bin/pip install Pillow numpy" >&2
    exit 1
fi

echo "==> preparing wrap-around artwork in $out"
"$python" "$here/prepare_test_art.py" "$raw" "$out"
echo "==> done: $out"
