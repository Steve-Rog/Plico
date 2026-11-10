#!/usr/bin/env bash
# Local macOS release build of Plico.app, signed with a stable local identity.
#
# Ad-hoc signed builds are matched by macOS privacy permissions (Accessibility) through their
# cdhash, which changes on every build, so the permission had to be granted again each time.
# Signing with a fixed certificate makes the requirement "identifier app.plico + this
# certificate", which survives rebuilds.
#
# One-time setup: Certificate Assistant -> "Crea un certificato per te stesso", name "Plico Dev",
# identity type "Primo livello autofirmato", certificate type "Firma codice".
# Another identity: PLICO_SIGNING_IDENTITY="Name" scripts/build-mac-app.sh
set -euo pipefail

identity="${PLICO_SIGNING_IDENTITY:-Plico Dev}"

if ! security find-identity -p codesigning | grep -q "\"${identity}\""; then
  echo "Signing identity \"${identity}\" not found in the keychain; see the header of this script." >&2
  exit 1
fi

cd "$(dirname "$0")/.."

APPLE_SIGNING_IDENTITY="${identity}" pnpm tauri build --bundles app \
  -c '{"bundle":{"createUpdaterArtifacts":false}}'

app="src-tauri/target/release/bundle/macos/Plico.app"
codesign -d -r- "${app}" 2>&1 | grep designated
