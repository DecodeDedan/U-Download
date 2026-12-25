#!/bin/bash
# Builds the Google Play edition: one signed bundle per processor type, to be
# uploaded together in one release. Extra arguments go to `tauri android build`.
set -euo pipefail
cd "$(dirname "$0")/.."

export UDL_EDITION=play
# Phones pay for every megabyte; this halves the native library.
export CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s

app=gen/android/app
version=$(node -p "require('./tauri.android.conf.json').version")
out="$app/build/play"
mkdir -p "$out"

for pair in aarch64:arm64-v8a armv7:armeabi-v7a; do
  export UDL_PLAY_ABI="${pair%%:*}"
  abi="${pair##*:}"
  npm run tauri -- android build --aab --features play --target "$UDL_PLAY_ABI" "$@"
  bundle="$out/U-Download-Play-$version-$abi.aab"
  cp "$app/build/outputs/bundle/universalRelease/app-universal-release.aab" "$bundle"
  # A library left over from another build would reach phones it cannot run on.
  libraries=$(unzip -Z1 "$bundle" 'base/lib/*')
  if [ "$libraries" != "base/lib/$abi/libu_download_lib.so" ]; then
    echo "Unexpected libraries in $bundle:" "$libraries" >&2
    exit 1
  fi
done
ls -l "$out"
