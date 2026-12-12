#!/usr/bin/env bash
# Builds the APK without Gradle: cargo for the Rust library, then javac, d8, aapt2, zipalign and apksigner of the
# Android SDK.
#
#   ./build.sh            release APK, arm64-v8a and armeabi-v7a  -> target/apk/DoorMojiStudio.apk
#   ./build.sh --debug    debug build of the Rust library, arm64-v8a only (faster)
#   ./build.sh --emulator x86_64 only, for the Android emulator
#   ./build.sh --install  also install it with adb and start it
#
# Needs: rustup targets aarch64-linux-android and armv7-linux-androideabi, Android SDK with build-tools and a
# platform, the NDK, a JDK 17. ANDROID_HOME, ANDROID_NDK_HOME and JAVA_HOME select them; else the newest one in
# ~/Android/Sdk and ~/.local/opt/jdk-17* is used.
#
# Signing: ~/.android/debug.keystore (made when missing), or DOORMOJI_KEYSTORE with DOORMOJI_KEYSTORE_PASS,
# DOORMOJI_KEY_ALIAS and DOORMOJI_KEY_PASS (default: the keystore password).
#
# From the build.sh of OxideFPV.
set -euo pipefail
cd "$(dirname "$0")"

PROFILE=release
INSTALL=0
EMULATOR=0
for arg in "$@"; do
    case "$arg" in
        --debug) PROFILE=debug ;;
        --install) INSTALL=1 ;;
        --emulator) EMULATOR=1 ;;
        *) echo "unknown option $arg" >&2; exit 2 ;;
    esac
done

SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
NDK=${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1 || true)}
[ -n "$NDK" ] || { echo "The Android NDK is missing (sdkmanager \"ndk;27.2.12479018\")" >&2; exit 1; }
BUILD_TOOLS=$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)
# The platform of the target SDK: a newer one can be a preview (CI runners have them).
API=${ANDROID_PLATFORM:-34}
PLATFORM=$SDK/platforms/android-$API
[ -d "$PLATFORM" ] || { echo "Android platform $PLATFORM is missing (sdkmanager \"platforms;android-$API\")" >&2; exit 1; }
ANDROID_JAR=$PLATFORM/android.jar
if [ -z "${JAVA_HOME:-}" ]; then
    JAVA_HOME=$(ls -d "$HOME"/.local/opt/jdk-17* 2>/dev/null | sort -V | tail -1 || true)
fi
export JAVA_HOME PATH="$JAVA_HOME/bin:$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin:$HOME/.cargo/bin:$PATH"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
VERSION_CODE=$(echo "$VERSION" | awk -F. '{ print $1 * 10000 + $2 * 100 + $3 }')
OUT=target/apk
STAGE=$OUT/stage
rm -rf "$OUT"
mkdir -p "$STAGE/classes" "$STAGE/lib"

# Rust library.
declare -A ABI=([aarch64-linux-android]=arm64-v8a [armv7-linux-androideabi]=armeabi-v7a [x86_64-linux-android]=x86_64)
TARGETS=(aarch64-linux-android armv7-linux-androideabi)
CARGO_FLAGS=(--release)
if [ "$PROFILE" = debug ]; then
    TARGETS=(aarch64-linux-android)
    CARGO_FLAGS=()
fi
if [ "$EMULATOR" = 1 ]; then
    TARGETS=(x86_64-linux-android)
fi
for t in "${TARGETS[@]}"; do
    echo "== cargo $t ($PROFILE)"
    cargo build --lib --target "$t" "${CARGO_FLAGS[@]}"
    mkdir -p "$STAGE/lib/${ABI[$t]}"
    cp "target/$t/$PROFILE/libdoormojistudio.so" "$STAGE/lib/${ABI[$t]}/"
done

# Java.
echo "== javac, d8"
find android/java -name '*.java' > "$STAGE/sources.txt"
javac --release 11 -Xlint:-options -classpath "$ANDROID_JAR" -d "$STAGE/classes" @"$STAGE/sources.txt"
"$BUILD_TOOLS/d8" --release --min-api 26 --lib "$ANDROID_JAR" --output "$STAGE" $(find "$STAGE/classes" -name '*.class')

# Resources and manifest.
echo "== aapt2"
"$BUILD_TOOLS/aapt2" compile --dir android/res -o "$STAGE/res.zip"
"$BUILD_TOOLS/aapt2" link -o "$STAGE/base.apk" -I "$ANDROID_JAR" --manifest android/AndroidManifest.xml \
    --min-sdk-version 26 --target-sdk-version "$API" --version-code "$VERSION_CODE" --version-name "$VERSION" \
    "$STAGE/res.zip"

# The dex is compressed; the libraries are stored, so Android maps them from the APK (extractNativeLibs=false).
python3 -I - "$STAGE" <<'EOF'
import os, sys, zipfile
stage = sys.argv[1]
with zipfile.ZipFile(os.path.join(stage, "base.apk"), "a") as z:
    z.write(os.path.join(stage, "classes.dex"), "classes.dex", zipfile.ZIP_DEFLATED)
    for abi in sorted(os.listdir(os.path.join(stage, "lib"))):
        for name in sorted(os.listdir(os.path.join(stage, "lib", abi))):
            z.write(os.path.join(stage, "lib", abi, name), f"lib/{abi}/{name}", zipfile.ZIP_STORED)
EOF

# 16 KiB alignment of the stored libraries, for devices with 16 KiB pages.
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$STAGE/base.apk" "$STAGE/aligned.apk"

KEYSTORE=${DOORMOJI_KEYSTORE:-$HOME/.android/debug.keystore}
if [ ! -f "$KEYSTORE" ]; then
    echo "== new debug keystore $KEYSTORE"
    mkdir -p "$(dirname "$KEYSTORE")"
    keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US" >/dev/null
fi
STORE_PASS=${DOORMOJI_KEYSTORE_PASS:-android}
"$BUILD_TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-pass pass:"$STORE_PASS" \
    --ks-key-alias "${DOORMOJI_KEY_ALIAS:-androiddebugkey}" --key-pass pass:"${DOORMOJI_KEY_PASS:-$STORE_PASS}" \
    --out "$OUT/DoorMojiStudio.apk" "$STAGE/aligned.apk"
"$BUILD_TOOLS/apksigner" verify "$OUT/DoorMojiStudio.apk"
ls -l "$OUT/DoorMojiStudio.apk"

if [ "$INSTALL" = 1 ]; then
    adb install -r "$OUT/DoorMojiStudio.apk"
    adb shell am start -n io.github.reutertu3.doormoji/.MainActivity
fi
