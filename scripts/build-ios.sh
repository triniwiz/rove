#!/bin/bash
# Builds the Rust core for iOS and Mac Catalyst into packages/rove-native/platforms/ios/RoveCore.xcframework.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/paths.sh
export RUSTFLAGS="${RUSTFLAGS:-} $REMAP"
export IPHONEOS_DEPLOYMENT_TARGET=16.0
TARGETS=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-ios-macabi)
for t in "${TARGETS[@]}"; do FLAGS+=(--target "$t"); done
cargo build -p rove-bridge --release "${FLAGS[@]}"

OUT=packages/rove-native/platforms/ios/RoveCore.xcframework
STAGE=target/ios-stage
rm -rf "$STAGE" && mkdir -p "$STAGE"
lipo -create target/{aarch64-apple-ios-sim,x86_64-apple-ios}/release/librove_bridge.a -output "$STAGE/librove_bridge.a"
rm -rf "$OUT"
xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/librove_bridge.a \
  -library "$STAGE/librove_bridge.a" \
  -library target/aarch64-apple-ios-macabi/release/librove_bridge.a \
  -output "$OUT"
