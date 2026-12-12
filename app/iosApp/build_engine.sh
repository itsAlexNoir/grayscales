#!/bin/sh
# Run by Xcode: builds the Rust engine for the platform being built.
set -e
cd "$SRCROOT/../../engine"
# A clean environment, so that the iOS SDK settings do not leak into the
# build scripts Cargo runs on the Mac itself.
env -i HOME="$HOME" DEVELOPER_DIR="$DEVELOPER_DIR" \
  PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/usr/bin:/bin" \
  IPHONEOS_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" \
  cargo build --release -p gs-ffi --target "$RUST_TARGET"
