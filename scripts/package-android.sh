#!/usr/bin/env bash
#
# Build an Android APK.
#
#   scripts/package-android.sh                 # release, every ABI in Cargo.toml
#   scripts/package-android.sh --debug         # a debuggable build
#   scripts/package-android.sh --abi aarch64-linux-android   # just one, to save a build
#   scripts/package-android.sh --run           # build, install on the attached device, follow logcat
#
# An APK is four things: a shared library the system `dlopen`s, a binary
# `AndroidManifest`, the app's assets, and a signature. `cargo-apk` assembles all
# four — driving the NDK build, writing the manifest out of
# `[package.metadata.android]` in `Cargo.toml`, packing the artwork and signing
# the result — so this repository needs no Gradle project to keep in step, and
# this script is the whole of the Android tooling.
#
# WHY THE APK IS BUILT FROM AN EXAMPLE: Android runs an app's native code out of
# a `.so` rather than an executable, so the crate has to be buildable as a
# `cdylib`, and `cargo-apk` rejects a plain binary outright. The `cdylib` is
# declared as the *example* `rust_coverflow` — see `Cargo.toml` — because Cargo
# builds examples only when they are asked for: the desktop `cargo run`, the
# `cargo test-host` suite and the wasm build are all left exactly as they were,
# and `cargo apk build --example` is the one thing that asks for the shared
# library the APK is built around.
#
# The one-time setup, none of it inside this repository:
#
#   - the Android SDK and NDK, with `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) set.
#     The NDK is found under `$ANDROID_HOME/ndk/` unless `ANDROID_NDK_HOME` names
#     one, because `cargo-apk` itself only reads the latter.
#   - a JDK 11 or newer. `apksigner`, `zipalign` and `keytool` come from the
#     build-tools as Java programs, and the newest build-tools refuse to run on
#     the JDK a distribution usually ships as `java`. This script looks for a
#     newer one and points `JAVA_HOME` at it.
#
# The script adds the Rust targets and installs `cargo-apk` itself, since both
# are the project's business rather than the machine's.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"

name="rust-coverflow"      # the APK's file name, from `apk_name` in Cargo.toml
example="rust_coverflow"   # the `cdylib` example the APK is built from
# Kept in step with `build_targets` in Cargo.toml by hand: the list is named
# rather than derived because it is also the list `rustup target add` needs, and
# a wrong name there is a build that stops rather than an image that will not
# install.
default_abis=(aarch64-linux-android)
release=1
run=0
abi=""

usage() {
    sed -n '3,9p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
    case "$1" in
    --debug) release=0 ;;
    --release) release=1 ;;
    --run) run=1 ;;
    --abi)
        shift
        if [ -z "${1:-}" ]; then
            echo "error: --abi needs a Rust target triple, e.g. aarch64-linux-android" >&2
            exit 2
        fi
        abi="$1"
        ;;
    -h | --help)
        usage
        exit 0
        ;;
    *)
        echo "error: unknown argument '$1'" >&2
        echo >&2
        usage >&2
        exit 2
        ;;
    esac
    shift
done

cd "$root"

# 1. The Android SDK. `cargo-apk` reads `ANDROID_HOME` (or the older
#    `ANDROID_SDK_ROOT`) and nothing else, so a value already in the environment
#    wins; failing that, look where a plain `sdkmanager` install lands.
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$sdk" ]; then
    for candidate in "$HOME/Android/Sdk" "$HOME/Android" "$HOME/Library/Android/sdk"; do
        if [ -d "$candidate" ]; then
            sdk="$candidate"
            break
        fi
    done
fi
if [ -z "$sdk" ] || [ ! -d "$sdk" ]; then
    echo "error: no Android SDK found." >&2
    echo "       Install it, or set ANDROID_HOME to where it lives." >&2
    exit 1
fi
export ANDROID_HOME="$sdk"
echo "==> SDK: $ANDROID_HOME"

# 2. The NDK. `cargo-apk` only looks for `ANDROID_NDK_HOME` (and its older
#    spellings) — it does not scan `$ANDROID_HOME/ndk`, which is where the SDK
#    manager puts them — so pick the newest installation and export it.
ndk="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [ -z "$ndk" ] && [ -d "$sdk/ndk-bundle" ]; then
    ndk="$sdk/ndk-bundle"
fi
if [ -z "$ndk" ] && [ -d "$sdk/ndk" ]; then
    ndk="$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
fi
if [ -z "$ndk" ] || [ ! -d "$ndk" ]; then
    echo "error: no Android NDK found under $sdk/ndk." >&2
    echo "       Install one with: sdkmanager 'ndk;<version>'" >&2
    echo "       or point ANDROID_NDK_HOME at an existing installation." >&2
    exit 1
fi
export ANDROID_NDK_HOME="$ndk"
echo "==> NDK: $ANDROID_NDK_HOME"

# 3. A JDK the build-tools will run on. `apksigner` and `zipalign` are Java
#    programs in `build-tools/`, and the newest want a JDK 11 or later, which
#    the `java` on a distribution's PATH often is not — hence the search rather
#    than trusting `JAVA_HOME`.
java_major() {
    "$1/bin/java" -version 2>&1 |
        sed -n 's/.*version "\([0-9][0-9]*\)\..*/\1/p' | head -n 1
}
find_jdk() {
    local dir major
    for dir in "${JAVA_HOME:-}" "$ANDROID_HOME/jbr" /usr/lib/jvm/java-2[1-9]-* \
        /usr/lib/jvm/java-1[7-9]-* /usr/lib/jvm/*; do
        [ -n "$dir" ] && [ -x "$dir/bin/java" ] || continue
        major="$(java_major "$dir")"
        # Java 8 and older report their version as "1.8", so a leading 1 is the
        # 8 line; anything else is already the feature release.
        [ -n "$major" ] || continue
        [ "$major" = "1" ] && major=8
        if [ "$major" -ge 11 ]; then
            echo "$dir"
            return 0
        fi
    done
    return 1
}
if ! jdk="$(find_jdk)"; then
    echo "error: no JDK 11 or newer found." >&2
    echo "       The build-tools' apksigner and keytool need one; install e.g." >&2
    echo "       openjdk-21-jdk-headless, or set JAVA_HOME at one." >&2
    exit 1
fi
export JAVA_HOME="$jdk"
PATH="$JAVA_HOME/bin:$PATH"
export PATH
echo "==> JDK: $JAVA_HOME"

# 4. The Rust targets. The toolchain is pinned in `rust-toolchain.toml`, which
#    rustup resolves for every command run from this directory, so the targets
#    have to be added to *that* toolchain — the one thing the file does not
#    carry. `.github/workflows/pages.yml` reads the channel the same way.
channel="$(awk -F'"' '/^channel =/ {print $2}' rust-toolchain.toml)"
if [ -z "$channel" ]; then
    echo "error: could not read the toolchain channel out of rust-toolchain.toml" >&2
    exit 1
fi
abis=("${default_abis[@]}")
[ -n "$abi" ] && abis=("$abi")
for target in "${abis[@]}"; do
    if rustup target list --installed --toolchain "$channel" 2>/dev/null | grep -qx "$target"; then
        continue
    fi
    echo "==> rustup target add $target --toolchain $channel"
    rustup target add "$target" --toolchain "$channel"
done

# 5. cargo-apk, which is the whole of the Android build. Installed against the
#    pinned toolchain on purpose: a distribution's default cargo can be too old
#    to even resolve cargo-apk's own dependencies.
if ! command -v cargo-apk >/dev/null 2>&1; then
    echo "==> cargo-apk is not on PATH; installing it"
    cargo +"$channel" install cargo-apk
fi

# 6. Signing. `cargo-apk` signs a debug build with a throwaway key it generates
#    for you, but refuses to sign a *release* one without a real keystore —
#    which is right, since the key is what lets a later build install over an
#    earlier one. Rather than stop with that, make one the first time and keep
#    it, so every release build after this is signed with the same key and
#    installs over the last. Point `CARGO_APK_RELEASE_KEYSTORE` at your own to
#    sign with that instead, which is what a real release should do.
if [ "$release" -eq 1 ] && [ -z "${CARGO_APK_RELEASE_KEYSTORE:-}" ]; then
    keystore="${RC_ANDROID_KEYSTORE:-$HOME/.android/rust-coverflow-release.keystore}"
    if [ ! -f "$keystore" ]; then
        echo "==> no release keystore; generating one at $keystore"
        echo "    (a throwaway key, so keep it: an update only installs over a build"
        echo "     signed with the same one. Sign a real release with your own instead.)"
        mkdir -p "$(dirname "$keystore")"
        keytool -genkeypair -keystore "$keystore" \
            -alias rust-coverflow -keyalg RSA -keysize 2048 -validity 10000 \
            -storepass android -keypass android \
            -dname "CN=rust-coverflow, OU=prototype, O=rust-coverflow, L=Unknown, ST=Unknown, C=US"
    fi
    export CARGO_APK_RELEASE_KEYSTORE="$keystore"
    export CARGO_APK_RELEASE_KEYSTORE_PASSWORD="${RC_ANDROID_KEYSTORE_PASSWORD:-android}"
fi

# 7. Build. Release by default: a debug Bevy `.so` is both slow and several
#    times the size, and `strip` above throws the symbols away regardless.
echo "==> cargo apk build --example $example$([ "$release" -eq 1 ] && echo ' --release')"
if [ -n "$abi" ]; then
    echo "    (targeting only $abi)"
fi

build_args=(apk build --example "$example")
[ "$release" -eq 1 ] && build_args+=(--release)
[ -n "$abi" ] && build_args+=(--target "$abi")

cargo "${build_args[@]}"

# 8. Where it landed, reported rather than assumed: `cargo-apk` writes under the
#    target directory, in an `apk/` folder beside the profile's own output, and
#    the exact shape of that path is the tool's business, not ours.
apk="$(find "$root/target" -type f -name "${name}*.apk" -printf '%T@ %p\n' 2>/dev/null |
    sort -rn | head -n 1 | cut -d' ' -f2-)"
if [ -z "$apk" ]; then
    echo "warning: the build finished but no .apk turned up under target/" >&2
    exit 1
fi

echo
echo "APK:  $apk"
echo "size: $(du -h "$apk" | cut -f1)"

if [ "$run" -eq 1 ]; then
    echo "==> cargo apk run --example $example (installing on the attached device)"
    run_args=(apk run --example "$example")
    [ "$release" -eq 1 ] && run_args+=(--release)
    [ -n "$abi" ] && run_args+=(--target "$abi")
    cargo "${run_args[@]}"
else
    echo
    echo "install it:  adb install -r '$apk'"
    echo "or run it:   scripts/package-android.sh --run"
fi
