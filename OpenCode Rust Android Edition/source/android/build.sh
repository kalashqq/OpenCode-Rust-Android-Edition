#!/usr/bin/env bash
# Build a self-contained WebView bundle even in Debug.
set -euo pipefail
cd "$(dirname "$0")"
mode=${1:-debug}
case "$mode" in
  debug) cargo_flags=(); tasks=(:app:assembleDebug);;
  release) cargo_flags=(--release); tasks=(:app:assembleRelease :app:bundleRelease);;
  *) echo 'Usage: ./build.sh [debug|release]' >&2; exit 2;;
esac
: "${ANDROID_HOME:?Set ANDROID_HOME}"
export NDK_HOME=${NDK_HOME:-$ANDROID_HOME/ndk/27.2.12479018}
export ANDROID_NDK_HOME=$NDK_HOME ANDROID_NDK_ROOT=$NDK_HOME
export PATH="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
export CC_aarch64_linux_android=aarch64-linux-android31-clang
export CXX_aarch64_linux_android=aarch64-linux-android31-clang++
export AR_aarch64_linux_android=llvm-ar RANLIB_aarch64_linux_android=llvm-ranlib
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=-Wl,-z,max-page-size=16384"
export TAURI_ANDROID_PROJECT_PATH="$PWD/src-tauri/gen/android"
export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$TAURI_ANDROID_PROJECT_PATH/app/src/main/java/dev/opencode/mobile/generated"
export WRY_ANDROID_PACKAGE=dev.opencode.mobile WRY_ANDROID_LIBRARY=opencode_mobile
export CARGO_TARGET_DIR="$PWD/src-tauri/target"
libs="$TAURI_ANDROID_PROJECT_PATH/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$WRY_ANDROID_KOTLIN_FILES_OUT_DIR" "$libs"
npm run build
cd src-tauri
cargo build --locked --target aarch64-linux-android "${cargo_flags[@]}"
llvm-strip --strip-debug "$CARGO_TARGET_DIR/aarch64-linux-android/$mode/libopencode_mobile.so" -o "$libs/libopencode_mobile.so"
cd "$TAURI_ANDROID_PROJECT_PATH"
./gradlew "${tasks[@]}"
# AGP places the JAR manifest last. JDK stream readers expect it first.
if [[ "$mode" == release && -n "${OPENCODE_KEYSTORE:-}" ]]; then
  bundle=app/build/outputs/bundle/release/app-release.aab
  jarsigner -keystore "$OPENCODE_KEYSTORE" -storepass:env OPENCODE_STORE_PASSWORD \
    -keypass:env OPENCODE_KEY_PASSWORD -signedjar "$bundle.signed" "$bundle" "$OPENCODE_KEY_ALIAS"
  jarsigner -verify "$bundle.signed"
  mv "$bundle.signed" "$bundle"
fi
