#!/usr/bin/env bash
# Import an optional Developer ID Application certificate for the current CI job.
#
# Inputs: APPLE_CERTIFICATE (base64 PKCS#12), APPLE_CERTIFICATE_PASSWORD,
# KEYCHAIN_PASSWORD (optional), RUNNER_TEMP, GITHUB_ENV.
# Outputs: MACOS_SIGN_IDENTITY and MACOS_KEYCHAIN in GITHUB_ENV, or printed to stdout.
# Without a certificate, the script succeeds and the packager uses ad-hoc signing.

set -euo pipefail
umask 077
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKAGING_DIR="$(cd "$HERE/.." && pwd)"
# shellcheck source=../common.sh
. "$PACKAGING_DIR/common.sh"

if [[ -z "${APPLE_CERTIFICATE:-}" ]]; then
    if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
        echo "::warning::APPLE_CERTIFICATE is not set; macOS artifacts will be ad-hoc signed and not notarized."
    else
        echo "warning: APPLE_CERTIFICATE is not set; macOS artifacts will be ad-hoc signed and not notarized." >&2
    fi
    exit 0
fi

TMP="${RUNNER_TEMP:-${TMPDIR:-/tmp}}"
KEYCHAIN="$TMP/scrupulous-signing-$$.keychain-db"
CERT="$TMP/scrupulous-signing-$$.p12"
KC_PASS="${KEYCHAIN_PASSWORD:-$(openssl rand -hex 24)}"
trap 'rm -f "$CERT"' EXIT
printf '%s' "$APPLE_CERTIFICATE" | base64 -D >"$CERT"
security create-keychain -p "$KC_PASS" "$KEYCHAIN"
security set-keychain-settings -lut 21600 "$KEYCHAIN"
security unlock-keychain -p "$KC_PASS" "$KEYCHAIN"
security import "$CERT" -P "${APPLE_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign -T /usr/bin/security \
    -t cert -f pkcs12 -k "$KEYCHAIN"
rm -f "$CERT"
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KC_PASS" "$KEYCHAIN" >/dev/null

EXISTING="$(security list-keychains -d user | sed -e 's/^[[:space:]]*//' -e 's/^"//' -e 's/"$//')"
KEYCHAINS=("$KEYCHAIN")
while IFS= read -r keychain; do
    [[ -n "$keychain" ]] && KEYCHAINS+=("$keychain")
done <<<"$EXISTING"
security list-keychains -d user -s "${KEYCHAINS[@]}"

IDENTITY="$(security find-identity -v -p codesigning "$KEYCHAIN" | awk '/Developer ID Application/ { print $2; exit }')"
if [[ -z "$IDENTITY" ]]; then
    security find-identity -v -p codesigning "$KEYCHAIN" >&2
    echo "error: certificate does not contain a valid Developer ID Application identity." >&2
    exit 1
fi
echo "Imported Developer ID Application identity $IDENTITY"
if [[ -n "${GITHUB_ENV:-}" ]]; then
    { echo "MACOS_SIGN_IDENTITY=$IDENTITY"; echo "MACOS_KEYCHAIN=$KEYCHAIN"; } >>"$GITHUB_ENV"
else
    echo "MACOS_SIGN_IDENTITY=$IDENTITY"
    echo "MACOS_KEYCHAIN=$KEYCHAIN"
fi
