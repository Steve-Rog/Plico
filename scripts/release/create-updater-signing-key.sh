#!/usr/bin/env bash
# One-time setup of the key that signs Plico's update packages (Tauri updater, minisign).
#
# Every installed Plico carries the PUBLIC key and installs an update only if its signature
# matches. Whoever holds the private key can push code to every Plico that updates itself, and
# losing it means no installed copy can update itself again (users would reinstall by hand once,
# with a build carrying a new public key). Keep the keychain backup this script makes.
#
# What it does:
#   1. generates a password-protected key pair with `tauri signer generate`;
#   2. stores the private key and its password as TAURI_SIGNING_PRIVATE_KEY and
#      TAURI_SIGNING_PRIVATE_KEY_PASSWORD in the `release` environment (main only), read by
#      .github/workflows/release.yml;
#   3. keeps a backup of both in the login keychain (generic passwords "Plico updater key" and
#      "Plico updater key password"), readable by no program without a Keychain prompt you
#      approve. Also copy both to your password manager, as separate entries;
#   4. prints the PUBLIC key (safe to publish: it goes in src-tauri/tauri.conf.json) and deletes
#      every temporary file.
#
# Run it yourself, once, on the Mac: scripts/release/create-updater-signing-key.sh
# It refuses to run when the secret already exists, unless --rotate is given (a new key means
# every installed copy must be updated by hand once).
set -euo pipefail

repo="Steve-Rog/Plico"
environment="release"
service="Plico updater key"
rotate="${1:-}"
root="$(cd "$(dirname "$0")/../.." && pwd)"

if ! command -v gh > /dev/null || ! gh auth status > /dev/null 2>&1; then
  echo "gh is not installed or not logged in." >&2
  exit 1
fi
tauri="${root}/node_modules/.bin/tauri"
if [[ ! -x "${tauri}" ]] || ! command -v node > /dev/null; then
  echo "Run pnpm install in ${root} first (the Tauri CLI and Node are needed)." >&2
  exit 1
fi

# The environment holds the secrets; it only accepts runs from main (created by the certificate
# script too: both are idempotent).
gh api -X PUT "repos/${repo}/environments/${environment}" \
  -F 'deployment_branch_policy[protected_branches]=false' \
  -F 'deployment_branch_policy[custom_branch_policies]=true' > /dev/null
if ! gh api "repos/${repo}/environments/${environment}/deployment-branch-policies" \
  --jq '.branch_policies[].name' | grep -qx main; then
  gh api -X POST "repos/${repo}/environments/${environment}/deployment-branch-policies" \
    -f name=main -f type=branch > /dev/null
fi

# A failing `gh` aborts here (set -e) instead of looking like "no secret yet".
existing="$(gh secret list -R "${repo}" --env "${environment}" --json name --jq '.[].name')"
if grep -qx TAURI_SIGNING_PRIVATE_KEY <<< "${existing}" && [[ "${rotate}" != "--rotate" ]]; then
  echo "TAURI_SIGNING_PRIVATE_KEY already exists. Re-run with --rotate to replace it" >&2
  echo "(every installed Plico then needs one manual update)." >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
chmod 700 "${work}"

password="$(/usr/bin/openssl rand -hex 24)"
# `tauri signer generate` only takes the password as an argument; it is visible in the process
# list for the second the command runs, on this Mac only. The project's own CLI, not `pnpm`
# (often missing from a login shell's PATH when Node comes from nvm).
"${tauri}" signer generate --ci -w "${work}/plico.key" -p "${password}" > /dev/null

gh secret set TAURI_SIGNING_PRIVATE_KEY -R "${repo}" --env "${environment}" < "${work}/plico.key"
printf '%s' "${password}" \
  | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R "${repo}" --env "${environment}"

# -U replaces an older backup (rotation). -T "": no program, `security` included, reads the
# items without a Keychain prompt (without it, any process of this user could read them
# silently while the keychain is unlocked). Like the signer, `-w` puts the value in the process
# list for a moment, on this Mac only. Read back (Keychain asks first) with:
#   security find-generic-password -s "Plico updater key" -w
keychain="${HOME}/Library/Keychains/login.keychain-db"
security add-generic-password -U -T "" -a release -s "${service}" \
  -w "$(cat "${work}/plico.key")" "${keychain}"
security add-generic-password -U -T "" -a release -s "${service} password" -w "${password}" \
  "${keychain}"

echo "Done. Secrets set in ${repo} (environment ${environment}); backup in the login keychain"
echo "as \"${service}\" and \"${service} password\" (reading them asks for approval)."
echo "Copy both to your password manager too, as separate entries: without this key no"
echo "installed Plico can update itself again."
echo "PUBLIC key (paste it to Claude; it goes in src-tauri/tauri.conf.json):"
cat "${work}/plico.key.pub"
echo
