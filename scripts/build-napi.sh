#!/bin/bash
# Builds rove.node for the machine this runs on. Usage: build-napi.sh [windows|linux|xbox]
# TARGET picks another Rust target. Run it on Windows (Git Bash) for windows and xbox, and on Linux for linux.
set -euo pipefail
cd "$(dirname "$0")/.."
HOST=${TARGET:-$(rustc -vV | sed -n 's/^host: //p')}
case "$HOST" in
  x86_64-*) ARCH=x64 ;;
  aarch64-*) ARCH=arm64 ;;
  *) echo "unsupported host: $HOST"; exit 1 ;;
esac
case "$HOST" in
  *windows*) PLATFORM=${1:-windows}; LIB=rove_napi.dll
    export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$(cygpath -w "$HOME")=/build" ;;
  *linux*) PLATFORM=${1:-linux}; LIB=librove_napi.so ;;
  *) PLATFORM=${1:-}; LIB=librove_napi.dylib ;;
esac
case "$HOST" in
  *windows*) ;;
  *) . scripts/paths.sh; export RUSTFLAGS="${RUSTFLAGS:-} $REMAP" ;;
esac
cargo build -p rove-napi --profile release-napi ${TARGET:+--target "$TARGET"}
BUILT=target/${TARGET:+$TARGET/}release-napi/$LIB
case "$PLATFORM" in
  windows) DEST=windows/$ARCH ;;
  xbox) [ "$ARCH" = x64 ] || { echo "Xbox is x64"; exit 1; }; DEST=xbox/x64 ;;
  linux) DEST=linux/lib/$ARCH ;;
  *) cp "$BUILT" target/rove.node; echo target/rove.node; exit ;;
esac
DEST=packages/rove-native/platforms/$DEST
mkdir -p "$DEST" && cp "$BUILT" "$DEST/rove.node"
echo "$DEST/rove.node"
