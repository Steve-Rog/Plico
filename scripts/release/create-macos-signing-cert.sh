#!/usr/bin/env bash
# One-time setup of the self-signed certificate that signs the macOS release builds.
#
# Plico has no Apple Developer account, so macOS releases are not notarized: Gatekeeper asks
# for "Open Anyway" once per downloaded version. Signing every release with the SAME certificate
# keeps the app's designated requirement stable ("identifier app.plico + this certificate"), so
# the Accessibility permission (needed to paste) survives updates.
#
# What it does:
#   1. creates a code-signing key and a self-signed certificate ("Plico Release", 20 years);
#   2. stores it, base64-encoded with a random password, as the secrets MACOS_CERTIFICATE and
#      MACOS_CERTIFICATE_PASSWORD of the `release` environment (main only), read by
#      .github/workflows/release.yml;
#   3. imports it into the login keychain as the backup copy, without letting any program sign
#      with it silently (export it again from Keychain Access if the secret must be restored);
#   4. deletes every temporary file. Nothing is printed except the certificate fingerprint.
#
# Run it yourself, once, on the Mac: scripts/release/create-macos-signing-cert.sh
# A new certificate changes the signature: every user would grant Accessibility again once.
# So it refuses to run when the secret already exists, unless --rotate is given.
#
# If the key may have leaked: anyone holding it can sign a binary as app.plico that inherits the
# Accessibility grant of every Mac that trusted Plico. Run with --rotate, publish a new release,
# and tell users to remove Plico from System Settings → Privacy & Security → Accessibility (or run
# `tccutil reset Accessibility app.plico`) and grant it again to the new version.
set -euo pipefail

repo="Steve-Rog/Plico"
environment="release"
name="Plico Release"
rotate="${1:-}"

if ! command -v gh > /dev/null || ! gh auth status > /dev/null 2>&1; then
  echo "gh is not installed or not logged in." >&2
  exit 1
fi

# The environment holds the secrets; it only accepts runs from main.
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
if grep -qx MACOS_CERTIFICATE <<< "${existing}" && [[ "${rotate}" != "--rotate" ]]; then
  echo "MACOS_CERTIFICATE already exists. Re-run with --rotate to replace it" >&2
  echo "(users then grant Accessibility again once)." >&2
  exit 1
fi
if [[ "${rotate}" == "--rotate" ]]; then
  security delete-identity -c "${name}" "${HOME}/Library/Keychains/login.keychain-db" \
    > /dev/null 2>&1 || true
fi

# The system LibreSSL writes a PKCS#12 the macOS keychain can import; OpenSSL 3 needs -legacy.
openssl_bin=/usr/bin/openssl
legacy=()
if ! "${openssl_bin}" version | grep -q LibreSSL; then
  legacy=(-legacy)
fi

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
chmod 700 "${work}"

cat > "${work}/cert.cnf" <<EOF
[req]
distinguished_name = dn
prompt = no
x509_extensions = ext
[dn]
CN = ${name}
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
EOF

"${openssl_bin}" req -x509 -newkey rsa:3072 -nodes -days 7300 -config "${work}/cert.cnf" \
  -keyout "${work}/key.pem" -out "${work}/cert.pem" 2> /dev/null
password="$("${openssl_bin}" rand -hex 24)"
export PLICO_P12_PASSWORD="${password}"
# `${legacy[@]+...}`: macOS ships bash 3.2, where an empty array under `set -u` is "unbound".
"${openssl_bin}" pkcs12 -export ${legacy[@]+"${legacy[@]}"} -name "${name}" \
  -inkey "${work}/key.pem" -in "${work}/cert.pem" \
  -out "${work}/cert.p12" -passout env:PLICO_P12_PASSWORD
unset PLICO_P12_PASSWORD

base64 -i "${work}/cert.p12" | gh secret set MACOS_CERTIFICATE -R "${repo}" --env "${environment}"
printf '%s' "${password}" \
  | gh secret set MACOS_CERTIFICATE_PASSWORD -R "${repo}" --env "${environment}"

# No -T: a program that wants to use the backup key must ask (Keychain shows a prompt).
security import "${work}/cert.p12" -k "${HOME}/Library/Keychains/login.keychain-db" \
  -P "${password}" > /dev/null

fingerprint="$("${openssl_bin}" x509 -in "${work}/cert.pem" -noout -fingerprint -sha1 \
  | sed 's/.*=//; s/://g')"
echo "Done. Secrets set in ${repo} (environment ${environment}); backup in the login keychain"
echo "as \"${name}\". Certificate SHA-1 (public; the release notes print it as the leaf hash):"
echo "${fingerprint}"
