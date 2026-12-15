#!/usr/bin/env bash
# Shared macOS signing, notarization, retry, and mounted-image verification helpers.
# shellcheck shell=bash

scrupulous_macos_sign() {
    local identity="${MACOS_SIGN_IDENTITY:--}"
    local args=(--force --sign "$identity")
    if [[ "$identity" == "-" ]]; then
        args+=(--timestamp=none)
    else
        args+=(--timestamp)
    fi
    if [[ -n "${MACOS_KEYCHAIN:-}" ]]; then args+=(--keychain "$MACOS_KEYCHAIN"); fi
    args+=("$@")
    codesign "${args[@]}"
}

scrupulous_macos_stapler_retry() {
    local action="$1"
    local target="$2"
    local attempt
    for attempt in 1 2 3 4; do
        if xcrun stapler "$action" "$target"; then return 0; fi
        if [[ "$attempt" == 4 ]]; then break; fi
        echo "stapler $action failed (attempt $attempt of 4); retrying in $((attempt * 20)) seconds." >&2
        sleep "$((attempt * 20))"
    done
    echo "error: stapler $action $(basename "$target") failed after 4 attempts." >&2
    return 1
}

scrupulous_macos_notarize() {
    local file="$1"
    local output submission_id status
    echo "==> Notarizing $(basename "$file"); Apple processing can take several minutes."
    if output="$(xcrun notarytool submit "$file" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
        --team-id "$APPLE_TEAM_ID" --wait --timeout 1h --output-format json)"; then
        :
    else
        echo "$output"
    fi
    echo "$output"
    submission_id="$(printf '%s' "$output" | plutil -extract id raw -o - - 2>/dev/null || true)"
    status="$(printf '%s' "$output" | plutil -extract status raw -o - - 2>/dev/null || true)"
    if [[ "$status" != Accepted ]]; then
        if [[ -n "$submission_id" ]]; then
            xcrun notarytool log "$submission_id" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
                --team-id "$APPLE_TEAM_ID" || true
        fi
        echo "error: notarization of $(basename "$file") failed (status: ${status:-unknown})." >&2
        return 1
    fi
}

scrupulous_macos_hdiutil_retry() {
    local verb="$1"
    shift
    local attempt
    for attempt in 1 2 3 4 5; do
        if hdiutil "$verb" "$@"; then return 0; fi
        if [[ "$attempt" == 5 ]]; then break; fi
        echo "warning: hdiutil $verb failed (attempt $attempt of 5); retrying in $((attempt * 10)) seconds." >&2
        sleep "$((attempt * 10))"
    done
    echo "error: hdiutil $verb failed after 5 attempts." >&2
    return 1
}

scrupulous_macos_verify_dmg_app() {
    local dmg="$1"
    local work="$2"
    local notarized="${3:-0}"
    local mount="$work/mounted-dmg"
    local copied="$work/copied-app/Scrupulous.app"
    local mounted_app="$mount/Scrupulous.app"
    local attached=0
    local result=0

    mkdir -p "$mount" "$work/copied-app"
    if scrupulous_macos_hdiutil_retry attach -readonly -nobrowse -noautoopen -mountpoint "$mount" "$dmg" >/dev/null; then
        attached=1
    else
        echo "error: could not mount $(basename "$dmg") for verification." >&2
        return 1
    fi

    echo "==> Verifying Scrupulous.app from $(basename "$dmg")"
    codesign --verify --deep --strict --all-architectures --verbose=2 "$mounted_app" || result=1
    if [[ "$result" == 0 ]]; then
        ditto "$mounted_app" "$copied" || result=1
    fi
    if [[ "$result" == 0 ]]; then
        echo "==> Verifying a copied Scrupulous.app"
        codesign --verify --deep --strict --all-architectures --verbose=2 "$copied" || result=1
    fi
    if [[ "$result" == 0 && "$notarized" == 1 ]]; then
        xcrun stapler validate "$mounted_app" || result=1
        spctl --assess --type execute -vvv "$copied" || result=1
    fi
    if [[ "$result" != 0 ]]; then
        echo "error: Scrupulous.app in $(basename "$dmg") failed verification; extended attributes:" >&2
        xattr -lr "$mounted_app" >&2 || true
    fi

    if [[ "$attached" == 1 ]]; then
        if ! scrupulous_macos_hdiutil_retry detach "$mount" >/dev/null; then
            hdiutil detach "$mount" -force >/dev/null || result=1
        fi
    fi
    rm -rf "$work/copied-app"
    return "$result"
}
