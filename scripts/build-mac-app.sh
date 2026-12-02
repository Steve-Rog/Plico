#!/usr/bin/env bash
# Local macOS release build of Plico.app, signed with the same certificate as the published
# releases ("Plico Release", see scripts/release/create-macos-signing-cert.sh).
#
# macOS keeps ONE Accessibility entry per app identifier (app.plico) and ties it to the signature
# that obtained it. Local builds and downloaded releases must therefore share the certificate, or
# switching between them drops the permission. The certificate's backup copy in the login keychain
# signs local builds; the first time, Keychain asks whether codesign may use the key: choose
# "Always Allow".
# Another identity: PLICO_SIGNING_IDENTITY="Name" scripts/build-mac-app.sh
set -euo pipefail

identity="${PLICO_SIGNING_IDENTITY:-Plico Release}"

if ! security find-identity -p codesigning | grep -q "\"${identity}\""; then
  echo "Signing identity \"${identity}\" not found in the keychain: run" >&2
  echo "scripts/release/create-macos-signing-cert.sh, or set PLICO_SIGNING_IDENTITY." >&2
  exit 1
fi

cd "$(dirname "$0")/.."

APPLE_SIGNING_IDENTITY="${identity}" pnpm tauri build --bundles app

app="src-tauri/target/release/bundle/macos/Plico.app"
codesign -d -r- "${app}" 2>&1 | grep designated
