#!/bin/bash
# Builds the app for Mac Catalyst and opens it. Run build-ios.sh first.
#
# The NativeScript CLI has no Catalyst target, so it only prepares the iOS project (bundle, plugins,
# frameworks), and xcodebuild does the rest. It's signed ad hoc, to run on this Mac only; the hardened
# runtime would refuse to load frameworks signed that way.
set -euo pipefail
cd "$(dirname "$0")/../apps/rove"

# npm packages can't hold symlinks, and Mac frameworks need them, so core's arrive broken. Remove this
# once our core includes https://github.com/NativeScript/NativeScript/pull/11835.
for framework in node_modules/@nativescript/core/platforms/ios/*.xcframework/*-maccatalyst/*.framework; do
  name=$(basename "$framework" .framework)
  [ -L "$framework/$name" ] && continue
  [ -f "$framework/Versions/A/$name" ] || { echo "$framework has no binary" >&2; exit 1; }
  rm -rf "$framework/Versions/Current"
  ln -s A "$framework/Versions/Current"
  for item in "$framework/Versions/A"/*; do
    item=$(basename "$item")
    [ "$item" = _CodeSignature ] && continue
    rm -rf "${framework:?}/$item"
    ln -s "Versions/Current/$item" "$framework/$item"
  done
done

npx ns prepare ios

BUILD=platforms/ios/build
xcodebuild -project platforms/ios/rove.xcodeproj -scheme rove -configuration Debug \
  -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' -derivedDataPath "$BUILD/DerivedData/rove" \
  -skipPackagePluginValidation -quiet \
  SUPPORTS_MACCATALYST=YES DERIVE_MACCATALYST_PRODUCT_BUNDLE_IDENTIFIER=NO \
  ARCHS=arm64 ONLY_ACTIVE_ARCH=YES CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM= \
  ENABLE_HARDENED_RUNTIME=NO \
  build
[ "${1:-}" = --no-open ] || open "$BUILD/DerivedData/rove/Build/Products/Debug-maccatalyst/rove.app"
