#!/bin/bash
# Builds the Rust core for Android into packages/rove-native/platforms/android/jniLibs.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/paths.sh
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
BIN=$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)
API=24
OUT=packages/rove-native/platforms/android/jniLibs
FLAGS=()
# Rust target, clang target, Android ABI
ABIS=("aarch64-linux-android aarch64-linux-android arm64-v8a"
      "armv7-linux-androideabi armv7a-linux-androideabi armeabi-v7a"
      "x86_64-linux-android x86_64-linux-android x86_64")
for abi in "${ABIS[@]}"; do
  read -r rust clang _ <<<"$abi"
  under=${rust//-/_}
  upper=$(echo "$under" | tr '[:lower:]' '[:upper:]')
  export "CC_$under=$BIN/$clang$API-clang" "AR_$under=$BIN/llvm-ar"
  export "CARGO_TARGET_${upper}_LINKER=$BIN/$clang$API-clang"
  # Android 15 devices may use 16 KB memory pages.
  export "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384 $REMAP"
  FLAGS+=(--target "$rust")
done
cargo build -p rove-bridge --release "${FLAGS[@]}"
for abi in "${ABIS[@]}"; do
  read -r rust _ name <<<"$abi"
  mkdir -p "$OUT/$name"
  "$BIN/llvm-strip" -o "$OUT/$name/librove_bridge.so" "target/$rust/release/librove_bridge.so"
done
ls -lh "$OUT"/*/*.so
