#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/paths.sh
export RUSTFLAGS="${RUSTFLAGS:-} $REMAP"
export OHOS_NATIVE=${OHOS_NATIVE:-/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native}
[ -d "$OHOS_NATIVE" ] || { echo "Set OHOS_NATIVE to the native folder of the OpenHarmony SDK"; exit 1; }
BIN=$OHOS_NATIVE/llvm/bin
export PATH=$PATH:$OHOS_NATIVE/build-tools/cmake/bin
ARCH=${1:-arm64}
case "$ARCH" in
  arm64) CPU=aarch64 ;;
  x64) CPU=x86_64 ;;
  *) echo "Usage: build-harmonyos.sh [arm64|x64]"; exit 1 ;;
esac
TARGET=$CPU-unknown-linux-ohos
UNDER=${TARGET//-/_}
export "CARGO_TARGET_$(echo "$UNDER" | tr '[:lower:]' '[:upper:]')_LINKER=$BIN/$TARGET-clang"
export "CC_$UNDER=$BIN/$TARGET-clang" "CXX_$UNDER=$BIN/$TARGET-clang++" "AR_$UNDER=$BIN/llvm-ar"
cargo build -p rove-napi --profile release-napi --target $TARGET
DEST=packages/rove-native/platforms/harmonyos/lib/$ARCH
mkdir -p "$DEST" && cp "target/$TARGET/release-napi/librove_napi.so" "$DEST/rove.node"
echo "$DEST/rove.node"
