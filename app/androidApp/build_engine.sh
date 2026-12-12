#!/bin/sh
# Run by Gradle: builds the Rust engine and places it where Android packs it.
set -e
here=$(cd "$(dirname "$0")" && pwd)
ndk=${ANDROID_NDK_HOME:-$HOME/Library/Android/sdk/ndk/30.0.16248370}
bin=$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android29-clang"
export CC_aarch64_linux_android="$bin/aarch64-linux-android29-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cd "$here/../../engine"
cargo build --release -p gs-android --target aarch64-linux-android
out="$here/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$out"
cp target/aarch64-linux-android/release/libgs_android.so "$out/"
