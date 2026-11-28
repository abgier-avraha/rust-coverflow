#!/usr/bin/env bash
#
# Build and package a self-contained Windows build.
#
# The executable looks for `assets/` next to itself, so this assembles a folder
# holding the exe plus its artwork, then (by default) copies that folder to a
# native Windows directory. Launching from a native folder avoids both the
# missing-assets problem and the slow \\wsl.localhost\... share.
#
#   ./scripts/package-windows.sh
#
# Override the Windows destination with RC_WINDOWS_DEST; set it empty to skip
# the copy and keep the result in ./dist/.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
name="rust-coverflow-win"
dist="$root/dist/$name"
windows_dest="${RC_WINDOWS_DEST-/mnt/c/Users/$USER/Downloads/$name}"

echo "==> building: cargo build --release"
# Cargo picks up .cargo/config.toml from the working directory, and that file is
# what selects the Windows target - so build from the project root.
cd "$root"
cargo build --release

exe="$root/target/x86_64-pc-windows-gnu/release/rust-coverflow.exe"
if [ ! -f "$exe" ]; then
    echo "error: expected a Windows binary at $exe" >&2
    exit 1
fi

echo "==> assembling $dist"
rm -rf "$dist"
mkdir -p "$dist"
cp "$exe" "$dist/"
cp "$root/packaging/README.txt" "$dist/README.txt"

art="$root/assets/textures/gamecube"
if [ -d "$art" ]; then
    mkdir -p "$dist/assets/textures"
    cp -r "$art" "$dist/assets/textures/"
else
    echo "warning: no artwork at $art" >&2
    echo "         run ./scripts/fetch_test_art.sh first, or the cases render blank" >&2
fi

# The menu typeface is small, freely licensed and part of the repository, so it
# ships with the build rather than being fetched.
fonts="$root/assets/fonts"
if [ -d "$fonts" ]; then
    mkdir -p "$dist/assets"
    cp -r "$fonts" "$dist/assets/"
else
    echo "warning: no fonts at $fonts - the HUD would have no typeface" >&2
fi

# The backdrop's wave. Small and ours, and the build is blank behind the row
# without it: Bevy resolves a material's shader by path at runtime, so a missing
# one is not a build error, just an empty sky.
shaders="$root/assets/shaders"
if [ -d "$shaders" ]; then
    mkdir -p "$dist/assets"
    cp -r "$shaders" "$dist/assets/"
else
    echo "warning: no shaders at $shaders - the backdrop would render as clear colour" >&2
fi

# The hotkey prompts. Five folders of the icon set rather than all five families
# whole: the set is 1601 files and 20 MB, and the prompts this build can ask for
# all live in the keyboard's Alt style and the pads' Default ones. The folders are
# named rather than derived, because a prompt that is missing is not an error
# anywhere — it is a blank space beside a label.
prompts="$root/assets/textures/input"
if [ -d "$prompts" ]; then
    for folder in Keyboard_Mouse/Alt XGamepad/Default P4Gamepad/Default \
                  P5Gamepad/Default SGamepad/Default; do
        if [ -d "$prompts/$folder" ]; then
            mkdir -p "$dist/assets/textures/input/$folder"
            cp "$prompts/$folder"/T_*.png "$dist/assets/textures/input/$folder/"
        else
            echo "warning: no prompts at $prompts/$folder" >&2
        fi
    done
else
    echo "warning: no input icon set at $prompts - the action row's prompts would be blank" >&2
fi

if [ -n "$windows_dest" ] && [ -d "$(dirname "$windows_dest")" ]; then
    # Clearing the destination fails when the app is still running from it, and a
    # half-cleared copy is worse than a stale one: what is left behind is missing
    # artwork, and it fails silently rather than loudly. Removing the exe on its
    # own first is the test, because it is the file Windows will not let go of —
    # and unlike renaming it, which Windows allows even while it runs, a failed
    # removal destroys nothing and so can be checked before anything else is
    # touched. The file is replaced by the copy below either way.
    if [ -f "$windows_dest/rust-coverflow.exe" ] \
        && ! rm -f "$windows_dest/rust-coverflow.exe" 2>/dev/null; then
        echo "error: $windows_dest/rust-coverflow.exe is in use." >&2
        echo "       Close the running app and run this again." >&2
        exit 1
    fi

    echo "==> copying to $windows_dest"
    rm -rf "$windows_dest"
    mkdir -p "$windows_dest"
    cp -r "$dist/." "$windows_dest/"

    if command -v wslpath >/dev/null 2>&1; then
        echo
        echo "Ready to run: $(wslpath -w "$windows_dest")\\rust-coverflow.exe"
    fi
else
    echo "==> not copying to Windows (destination unavailable)"
    echo "    run: $dist/rust-coverflow.exe"
fi
