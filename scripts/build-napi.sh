#!/bin/bash
# Builds rove.node for the machine this runs on. Usage: build-napi.sh [windows|linux|xbox]
# Run it on Windows (Git Bash) for windows and xbox, and on Linux for linux.
set -euo pipefail
cd "$(dirname "$0")/.."
HOST=$(rustc -vV | sed -n 's/^host: //p')
case "$HOST" in
  x86_64-*) ARCH=x64 ;;
  aarch64-*) ARCH=arm64 ;;
  *) echo "unsupported host: $HOST"; exit 1 ;;
esac
case "$HOST" in
  *windows*) PLATFORM=${1:-windows}; LIB=rove_napi.dll ;;
  *linux*) PLATFORM=${1:-linux}; LIB=librove_napi.so ;;
  *) PLATFORM=${1:-}; LIB=librove_napi.dylib ;;
esac
cargo build -p rove-napi --profile release-napi
case "$PLATFORM" in
  windows) DEST=windows/$ARCH ;;
  xbox) [ "$ARCH" = x64 ] || { echo "Xbox is x64"; exit 1; }; DEST=xbox/x64 ;;
  linux) DEST=linux/lib/$ARCH ;;
  *) cp "target/release-napi/$LIB" target/rove.node; echo target/rove.node; exit ;;
esac
DEST=packages/rove-native/platforms/$DEST
mkdir -p "$DEST" && cp "target/release-napi/$LIB" "$DEST/rove.node"
echo "$DEST/rove.node"
