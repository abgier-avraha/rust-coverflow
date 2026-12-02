#!/usr/bin/env bash
#
# Build an Android APK.
#
#   scripts/package-android.sh                 # release
#   scripts/package-android.sh --debug         # a debuggable build, signed with the debug key
#   scripts/package-android.sh --abi x86_64-linux-android   # just one, to save a build
#   scripts/package-android.sh --run           # build, install on the attached device, launch it
#
# An APK is four things: a shared library the system `dlopen`s, a binary
# `AndroidManifest`, the app's assets, and a signature. Two tools make it. Cargo
# builds the library, because it is Rust; Gradle does the rest, from the project
# in `android/`.
#
# WHY GRADLE IS HERE AT ALL, when the app has exactly one Java class — and what
# that class is now for. It no longer taps the pad: on a `NativeActivity` the
# activity's input callbacks are never called at all, because the native glue reads
# the input queue itself. So the buttons and a switch d-pad arrive through winit's
# key events, and the sticks — with a d-pad that is a hat — through the two patched
# crates in `vendor/`. What `MainActivity` is still for is `onCreate`: it scans the
# input devices and tells Rust the pad's name and ids, which is what the prompt
# artwork is chosen from, and it loads the library by name, without which JNI cannot
# find anything in it. See the notes there and `src/pad.rs` for the whole argument.
# Shipping Java means a dex, a dex means a build step that makes one, and `cargo-apk`
# cannot. Hence Gradle: one `build.gradle` in `android/`, and the manifest and the
# activity beside it. The native glue is untouched — the entry point is still
# `ANativeActivity_onCreate`, still looked up through `android.app.lib_name` — so
# this swap costs nothing but the build tool.
#
# WHY THE LIBRARY IS BUILT FROM AN EXAMPLE: Android runs an app's native code out
# of a `.so` rather than an executable, so the crate has to be buildable as a
# `cdylib`. That is declared as the *example* `rust_coverflow` — see `Cargo.toml` —
# because Cargo builds examples only when they are asked for: the desktop
# `cargo run`, the `cargo test-host` suite and the wasm build are all left exactly
# as they were, and this script is the one thing that asks for the shared library.
#
# The one-time setup, none of it inside this repository:
#
#   - the Android SDK and NDK, with `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) set.
#     The NDK is found under `$ANDROID_HOME/ndk/` unless `ANDROID_NDK_HOME` names
#     one.
#   - a JDK 17 or newer: Gradle needs one, and so do the build-tools Gradle drives
#     underneath. A distribution's `java` often is not one, so this script looks
#     for a newer JDK and points `JAVA_HOME` at it.
#
# The script adds the Rust targets itself, since that is the project's business
# rather than the machine's.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"

name="rust-coverflow"      # the APK's file name, and the Gradle module's label
package="com.abgieravraha.rustcoverflow"
activity=".MainActivity"
example="rust_coverflow"   # the `cdylib` example the library is built from
# The ABIs the APK carries, and the only place they are listed.
#
# One APK can hold several: Gradle packs every `jniLibs/<abi>/` folder it finds, and
# this project sets no `abiFilters`, so a 64-bit phone and a 32-bit one share one
# file rather than needing two. A device that is 64-bit only — which is most of them
# from Android 10 on — ignores the 32-bit library rather than rejecting the APK, so
# what carrying both costs is size and nothing else.
#
# Kept in step with the linker setup below by hand: the list is named rather than
# derived because it is also the Rust target names, and a wrong one is a build
# that stops rather than an image that will not install.
default_abis=(aarch64-linux-android armv7-linux-androideabi)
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

# 1. The Android SDK, which Gradle reads out of `ANDROID_HOME` (or the older
#    `ANDROID_SDK_ROOT`). A value already in the environment wins; failing that,
#    look where a plain `sdkmanager` install lands.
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

# 2. The NDK, for the C dependencies and the linker. Gradle can find it by
#    `ndkVersion` alone, but Cargo cannot: the targets below are what tell `cc` and
#    `rustc` which clang to use.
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
# The NDK ships one toolchain per host, and its name is the host it was unpacked
# for. Only the three the Android NDK supports are listed; anything else is a
# machine this has not been run on.
case "$(uname -s)" in
Linux) ndk_host=linux-x86_64 ;;
Darwin) ndk_host=darwin-x86_64 ;;
MINGW* | MSYS* | CYGWIN*) ndk_host=windows-x86_64 ;;
*)
    echo "error: unsupported host $(uname -s) for the Android NDK" >&2
    exit 1
    ;;
esac
ndk_bin="$ndk/toolchains/llvm/prebuilt/$ndk_host/bin"
if [ ! -d "$ndk_bin" ]; then
    echo "error: no toolchain at $ndk_bin" >&2
    exit 1
fi
echo "==> NDK: $ndk"

# 3. A JDK 17 or newer — a JDK, not a JRE. Gradle wants one, and the Android
#    plugin wants a program in it: before it compiles the app's own Java it builds
#    a JDK image out of the platform's `core-for-system-modules.jar`, and the tool
#    that does it is `jlink`, which a headless JRE does not have. A distribution
#    usually installs the JRE, so this searches rather than trusting `JAVA_HOME`,
#    and looks for `jlink` rather than for `java`: without the check the build dies
#    three minutes in on a `JdkImageTransform`, which reads as a Gradle bug rather
#    than as a missing program.
java_major() {
    "$1/bin/java" -version 2>&1 |
        sed -n 's/.*version "\([0-9][0-9]*\)\..*/\1/p' | head -n 1
}
find_jdk() {
    local dir major
    for dir in "${JAVA_HOME:-}" "$ANDROID_HOME/jbr" /usr/lib/jvm/java-2[1-9]-* \
        /usr/lib/jvm/java-1[7-9]-* /usr/lib/jvm/*; do
        [ -n "$dir" ] && [ -x "$dir/bin/java" ] || continue
        [ -x "$dir/bin/jlink" ] || continue
        major="$(java_major "$dir")"
        # Java 8 and older report their version as "1.8", so a leading 1 is the 8
        # line; anything else is already the feature release.
        [ -n "$major" ] || continue
        [ "$major" = "1" ] && major=8
        if [ "$major" -ge 17 ]; then
            echo "$dir"
            return 0
        fi
    done
    return 1
}
if ! jdk="$(find_jdk)"; then
    echo "error: no JDK 17 or newer found. A JRE is not enough — Gradle needs jlink." >&2
    echo "       Install one (openjdk-21-jdk-headless), or unpack a JDK 21 into" >&2
    echo "       \$ANDROID_HOME/jbr, which is where Android Studio keeps its own:" >&2
    echo "         curl -L https://api.adoptium.net/v3/binary/latest/21/ga/linux/x64/jdk/hotspot/normal/eclipse \\" >&2
    echo "           | tar -xz --strip-components=1 -C \"$ANDROID_HOME/jbr\"" >&2
    exit 1
fi
export JAVA_HOME="$jdk"
PATH="$JAVA_HOME/bin:$PATH"
export PATH
echo "==> JDK: $JAVA_HOME"

# 4. The Rust targets, and the toolchain to build them with. The toolchain is
#    pinned in `rust-toolchain.toml`, which rustup resolves for every command run
#    from this directory, so the targets have to be added to *that* toolchain —
#    the one thing the file does not carry.
channel="$(awk -F'"' '/^channel =/ {print $2}' rust-toolchain.toml)"
if [ -z "$channel" ]; then
    echo "error: could not read the toolchain channel out of rust-toolchain.toml" >&2
    exit 1
fi
abis=("${default_abis[@]}")
if [ -n "$abi" ]; then
    abis=("$abi")
fi

# Android's own name for each architecture, which is what the `jniLibs` folder has
# to be called, and the clang prefix the NDK uses for it. A target with neither is
# one this script does not know, and stops rather than guessing.
clang_triple() {
    case "$1" in
    aarch64-linux-android) echo aarch64-linux-android ;;
    x86_64-linux-android) echo x86_64-linux-android ;;
    armv7-linux-androideabi) echo armv7a-linux-androideabi ;;
    i686-linux-android) echo i686-linux-android ;;
    esac
}
jni_folder() {
    case "$1" in
    aarch64-linux-android) echo arm64-v8a ;;
    x86_64-linux-android) echo x86_64 ;;
    armv7-linux-androideabi) echo armeabi-v7a ;;
    i686-linux-android) echo x86 ;;
    esac
}
# The directory under the NDK's own `sysroot/usr/lib` that holds an architecture's
# libraries. The same name as the clang triple for three of the four; 32-bit ARM is
# the odd one out, and it is the only one that needed this: its compiler is
# `armv7a-linux-androideabi26-clang` because that is the ABI variant, and its
# libraries are filed under the plain `arm-linux-androideabi` because the ABI is a
# property of the target, not of the directory.
sysroot_triple() {
    case "$1" in
    armv7-linux-androideabi) echo arm-linux-androideabi ;;
    *) clang_triple "$1" ;;
    esac
}

# The API level the NDK's clang wrappers are named after, which is the app's
# `minSdk` — one of the two copies of it that have to agree, the other being
# `minSdk` in `android/app/build.gradle`. 26 is Android 8, which is Bevy's floor.
api=26
for target in "${abis[@]}"; do
    triple="$(clang_triple "$target")"
    if [ -z "$triple" ]; then
        echo "error: no clang triple known for the Rust target $target" >&2
        exit 2
    fi
    cc="$ndk_bin/${triple}${api}-clang"

    # rustc's linker, and what a build script compiling C looks for. Cargo's
    # variable for the linker is the target shouted with its hyphens turned into
    # underscores; `cc` reads the same spelling in lower case, and the hyphenated
    # name it documents first is not one bash will `export` at all.
    upper="$(echo "$target" | tr 'a-z-' 'A-Z_')"
    lower="$(echo "$target" | tr '-' '_')"
    export "CARGO_TARGET_${upper}_LINKER=$cc"
    export "CC_${lower}=$cc" "CC_${upper}=$cc"
    export "CXX_${lower}=${cc}++" "CXX_${upper}=${cc}++"
    export "AR_${lower}=$ndk_bin/llvm-ar" "AR_${upper}=$ndk_bin/llvm-ar"
    export "RANLIB_${lower}=$ndk_bin/llvm-ranlib" "RANLIB_${upper}=$ndk_bin/llvm-ranlib"

    if ! rustup target list --installed --toolchain "$channel" 2>/dev/null | grep -qx "$target"; then
        echo "==> rustup target add $target --toolchain $channel"
        rustup target add "$target" --toolchain "$channel"
    fi
done

# 5. The library itself. Release by default: a debug Bevy `.so` is both slow and
#    several times the size.
profile=release
if [ "$release" -eq 0 ]; then
    profile=debug
fi
build_args=(build --example "$example")
if [ "$release" -eq 1 ]; then
    build_args+=(--release)
fi
for target in "${abis[@]}"; do
    build_args+=(--target "$target")
done
echo "==> cargo ${build_args[*]}"
cargo "${build_args[@]}"

# 6. Hand it to Gradle. `app/src/main/jniLibs/<folder>/` is a source set Gradle
#    looks at by default, so this is the whole of the handover between the two
#    tools — nothing in `android/` mentions the library's name or where it came
#    from. Stripped on the way through: debug symbols are most of a Bevy `.so` and
#    nothing on a phone reads them.
#
#    Emptied first, because everything in it is this script's own doing — the folder
#    is git-ignored — and Gradle packs *every* architecture it finds there. Without
#    this, a run after any run that built a second ABI carries that ABI too: an APK
#    meant to be 64-bit only is not, and the one number `--abi` was asked to change
#    does not change.
rm -rf "$root/android/app/src/main/jniLibs"
for target in "${abis[@]}"; do
    folder="$(jni_folder "$target")"
    dest="$root/android/app/src/main/jniLibs/$folder"
    # An *example*'s output lands in `examples/` beside the profile directory; a
    # plain `[lib]` would land in the profile directory itself, so both are tried.
    src="$root/target/$target/$profile/examples/lib${example}.so"
    if [ ! -f "$src" ]; then
        src="$root/target/$target/$profile/lib${example}.so"
    fi
    if [ ! -f "$src" ]; then
        echo "error: the build produced no lib${example}.so for $target" >&2
        exit 1
    fi
    mkdir -p "$dest"
    cp "$src" "$dest/"
    # `--strip-unneeded` and not `--strip-debug`: a release build keeps its symbol
    # table, and for a shared library that is most of the file. What the dynamic
    # linker needs is kept, so this is a third off the APK and nothing lost that
    # anything on a phone reads.
    "$ndk_bin/llvm-strip" --strip-unneeded "$dest/lib${example}.so"

    # The NDK's C++ runtime goes beside it, which is what `android_shared_stdcxx`
    # in `Cargo.toml` asks for: Bevy's audio stack links libc++ as a *shared*
    # library, so the loader needs it in the same folder as the library that asks.
    # Gradle packs whatever it finds in `jniLibs` and knows nothing about what our
    # library imports, so this is by hand — and it is the kind of gap that shows up
    # only on the device: without it the app builds, installs, launches, and dies in
    # `NativeActivity.onCreate` with `library "libc++_shared.so" not found`.
    cxx="$ndk/toolchains/llvm/prebuilt/$ndk_host/sysroot/usr/lib/$(sysroot_triple "$target")/libc++_shared.so"
    if [ ! -f "$cxx" ]; then
        echo "error: no libc++_shared.so in the NDK's sysroot for $(sysroot_triple "$target")" >&2
        exit 1
    fi
    cp "$cxx" "$dest/"
    echo "==> $folder/lib${example}.so  ($(du -h "$dest/lib${example}.so" | cut -f1)) + libc++_shared.so"
done

# 7. The dex, the manifest, the assets and the signature. Gradle signs a debug
#    build with the debug key it already has; a *release* build it will only sign
#    if told which keystore to use, which is right, since the key is what lets a
#    later build install over an earlier one. Rather than stop with that, make one
#    the first time and keep it, so every release build after this is signed with
#    the same key. Point `RC_ANDROID_KEYSTORE` at your own to sign with that
#    instead, which is what a real release should do.
task=assembleRelease
gradle_args=(":app:$task")
if [ "$release" -eq 0 ]; then
    task=assembleDebug
    gradle_args=(":app:$task")
else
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
    gradle_args+=("-PRC_KEYSTORE=$keystore")
    gradle_args+=("-PRC_KEYSTORE_PASSWORD=${RC_ANDROID_KEYSTORE_PASSWORD:-android}")
fi

echo "==> ./gradlew $task"
# `--console=plain` because this output is read in a log rather than watched: no
# progress bars, no cursor rewriting, one line per task.
(cd "$root/android" && ./gradlew --console=plain "${gradle_args[@]}" < /dev/null)

# 8. Gradle writes its output under its own module's `build/`, which is not
#    somewhere to remember, so copy it out to `dist/` under the app's name and
#    report that — the same place `scripts/package-windows.sh` leaves its zip.
# The APK this run built, named rather than searched for: `ls -t` over both variants
# once handed back the *debug* APK after a release build, because a debug build a
# minute earlier was the newer file. The name is Gradle's default — module `app`,
# one variant — with a search inside that variant's own folder behind it, in case a
# future `archivesBaseName` changes it.
#
# `ls -t` and not `find -printf`: the latter is GNU's, and on macOS — one of the three
# machines this script is run from — it fails quietly into an empty string, so every
# build there ended with "no APK turned up" while the file sat one directory over.
built="$root/android/app/build/outputs/apk/$profile/app-$profile.apk"
if [ ! -f "$built" ]; then
    built="$(ls -t "$root"/android/app/build/outputs/apk/"$profile"/*.apk 2>/dev/null | head -n 1)"
fi
if [ -z "$built" ] || [ ! -f "$built" ]; then
    echo "warning: the build finished but no APK turned up under android/app/build/" >&2
    exit 1
fi
mkdir -p "$root/dist"
apk="$root/dist/${name}.apk"
cp "$built" "$apk"

# What went in, said out loud, and checked.
#
# An APK that quietly lacks the architecture a device needs is a failed install with
# nothing to read on the device's side — `INSTALL_FAILED_NO_MATCHING_ABIS` if you get
# to see it at all, and nothing at all from a file manager. So the architectures that
# were asked for are looked for in the finished file, and the build stops if one of
# them is not there: a build that reports a wrong APK is better than one that reports
# nothing.
packed=()
for target in "${abis[@]}"; do
    packed+=("$(jni_folder "$target")")
done
if command -v unzip >/dev/null 2>&1; then
    # `unzip -l` read once, and matched with `case`, rather than `unzip | grep -q`:
    # `-q` closes the pipe as soon as it matches, `unzip` dies of SIGPIPE, and under
    # `pipefail` that is the build reporting a failed check on an APK that is fine.
    listing="$(unzip -l "$apk")"
    for folder in "${packed[@]}"; do
        case "$listing" in
        *"lib/$folder/lib${example}.so"*) ;;
        *)
            echo "error: $folder is not in $apk, though it was built" >&2
            exit 1
            ;;
        esac
    done
fi

echo
echo "APK:  $apk  ($profile)"
echo "size: $(du -h "$apk" | cut -f1)"
echo "abis: ${packed[*]}"

if [ "$run" -eq 1 ]; then
    # Which adb to talk to the device with. On WSL the Linux `adb` cannot see a
    # device the Windows one has already claimed — the USB is the host's — and the
    # Windows one is reachable through interop as `adb.exe`. `$ADB` overrides the
    # search for a machine where neither is the answer.
    adb="${ADB:-}"
    if [ -z "$adb" ]; then
        for candidate in adb adb.exe; do
            # `tr -d '\r'` because the Windows adb writes CRLF, and a trailing
            # carriage return is the difference between a device being found and
            # not. `timeout` because a Linux adb with no device server to reach can
            # sit there rather than fail.
            if command -v "$candidate" >/dev/null 2>&1 &&
                timeout 10 "$candidate" devices 2>/dev/null | tr -d '\r' | grep -q 'device$'; then
                adb="$candidate"
                break
            fi
        done
    fi
    if [ -z "$adb" ]; then
        echo "error: no adb found with a device attached. Plug one in, or set \$ADB." >&2
        exit 1
    fi

    # A Windows adb needs a path Windows understands, and WSL publishes its own
    # filesystem under `\\wsl.localhost\<distro>`.
    install_path="$apk"
    case "$adb" in
    *.exe)
        if [ -n "${WSL_DISTRO_NAME:-}" ]; then
            install_path="\\\\wsl.localhost\\$WSL_DISTRO_NAME\\$(echo "${apk#/}" | tr '/' '\\')"
        fi
        ;;
    esac

    # `-d` because this replaces the `cargo-apk` build, whose version code was
    # higher than this one's: without it Android refuses the install as a
    # downgrade. It is a one-off — later builds of this app raise their own.
    echo "==> $adb install -r -d '$install_path'"
    "$adb" install -r -d "$install_path"
    echo "==> $adb shell am start -n $package/$activity"
    "$adb" shell am start -n "$package/$activity"
    echo
    echo "its own lines, once it is up:"
    echo "  $adb logcat -d | grep -iE 'rust-coverflow|bevy|pad' | tail -n 40"
else
    echo
    echo "install it:  adb install -r '$apk'"
    echo "or run it:   scripts/package-android.sh --run"
fi
