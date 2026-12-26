#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
unset APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH APPLE_SIGNING_IDENTITY
# Avoid Finder metadata in bundles inside cloud-synced source directories.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/Library/Caches/com.swen-app.swen/build}"
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export CARGO_PROFILE_RELEASE_DEBUG=0
node_modules/.bin/tauri build --ci --no-bundle -- --locked -j 6
node_modules/.bin/tauri bundle --ci --bundles app --config '{"bundle":{"macOS":{"signingIdentity":null}}}'
# Sync software can put Finder metadata back immediately after xattr removal.
# Stage the generated bundle outside the project before signing its helpers.
cache="$HOME/Library/Caches/com.swen-app.swen"
mkdir -p "$cache"
stage="$(mktemp -d "$cache/local-XXXXXXXX")"
app="$stage/随问.app"
ditto --norsrc --noextattr "$CARGO_TARGET_DIR/release/bundle/macos/随问.app" "$app"
for f in "$app"/Contents/Resources/resources/ocr-*; do
    codesign --force --sign - --timestamp=none "$f"
done
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict "$app"
printf '%s\n' "$app"
