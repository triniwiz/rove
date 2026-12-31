#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$1
shift
ROOT=packages/rove-native
OUT=target/prebuilt
LICENSES=THIRD-PARTY-LICENSES.txt
mkdir -p "$OUT"
node scripts/licenses.mjs "$ROOT/$LICENSES"
export COPYFILE_DISABLE=1
for platform in "$@"; do
  case "$platform" in
    ios) FILES=(platforms/ios/RoveCore.xcframework) ;;
    android) FILES=(platforms/android/jniLibs) ;;
    harmonyos | linux) FILES=(platforms/$platform/lib) ;;
    windows) FILES=(platforms/windows/x64/rove.node platforms/windows/arm64/rove.node) ;;
    xbox) FILES=(platforms/xbox/x64/rove.node) ;;
    *) echo "unknown platform: $platform"; exit 1 ;;
  esac
  for file in "${FILES[@]}"; do
    if LC_ALL=C grep -rlaE '/Users/|(^|[^a-z])/home/|[A-Z]:[\\/]Users[\\/]' "$ROOT/$file"; then
      echo "These contain paths of the computer they were built on. On Windows, build with CARGO_HOME outside your user folder."
      exit 1
    fi
  done
  tar -c --uid 0 --gid 0 --uname '' --gname '' --no-xattrs --exclude .DS_Store -C "$ROOT" "$LICENSES" "${FILES[@]}" | gzip -9n > "$OUT/rove-core-$platform.tar.gz"
  node -e '
    const fs = require("fs"), [version, platform, archive] = process.argv.slice(1), file = "packages/rove-native/prebuilt.json";
    const list = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file)) : {};
    const files = list.version === version ? list.files : {};
    files[platform] = require("crypto").createHash("sha256").update(fs.readFileSync(archive)).digest("hex");
    fs.writeFileSync(file, JSON.stringify({ version, files }, null, 2) + "\n");
  ' "$VERSION" "$platform" "$OUT/rove-core-$platform.tar.gz"
done
ls -lh "$OUT"
