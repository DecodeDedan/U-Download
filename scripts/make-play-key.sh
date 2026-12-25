#!/bin/bash
# Creates the Google Play upload key and tells the Android build where it is.
# The password is generated here and written only to gen/android/key.properties
# (git-ignored). It is never printed.
set -euo pipefail
umask 077
key="$HOME/udownload-play-upload.jks"
props="$(cd "$(dirname "$0")/.." && pwd)/gen/android/key.properties"
for file in "$key" "$props"; do
  if [ -e "$file" ]; then echo "$file already exists; nothing was changed."; exit 1; fi
done
UDL_KEY_PASSWORD="$(openssl rand -hex 24)"
export UDL_KEY_PASSWORD
keytool -genkeypair -keystore "$key" -alias upload -keyalg RSA -keysize 4096 -validity 10000 \
  -dname "CN=U-Download" -storepass:env UDL_KEY_PASSWORD -keypass:env UDL_KEY_PASSWORD
printf 'storeFile=%s\nstorePassword=%s\nkeyAlias=upload\nkeyPassword=%s\n' "$key" "$UDL_KEY_PASSWORD" "$UDL_KEY_PASSWORD" > "$props"
echo "Done. Back up both files somewhere safe:"
echo "  $key"
echo "  $props"
