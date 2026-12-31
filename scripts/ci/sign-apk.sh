#!/usr/bin/env bash
set -euo pipefail

usage="usage: sign-apk.sh <unsigned apk> <signed apk> <sha-256 of the certificate>, with VEGA_KEYSTORE_BASE64 and VEGA_KEYSTORE_PASSWORD"
unsigned="${1:?$usage}"
signed="${2:?$usage}"
certificate="${3:?$usage}"
: "${VEGA_KEYSTORE_BASE64:?$usage}" "${VEGA_KEYSTORE_PASSWORD:?$usage}"
tools="$ANDROID_HOME/build-tools/37.0.0"
private=$(mktemp -d)
trap 'rm -rf "$private"' EXIT
chmod 700 "$private"
base64 --decode <<<"$VEGA_KEYSTORE_BASE64" >"$private/key.p12"
unset VEGA_KEYSTORE_BASE64

"$tools/zipalign" -f -P 16 4 "$unsigned" "$private/aligned.apk"
"$tools/apksigner" sign --ks "$private/key.p12" --ks-type PKCS12 --ks-key-alias vega \
  --ks-pass env:VEGA_KEYSTORE_PASSWORD --out "$private/signed.apk" "$private/aligned.apk"
"$(dirname "$0")/check-apk-certificate.sh" "$private/signed.apk" "$certificate"
mkdir -p "$(dirname "$signed")"
mv "$private/signed.apk" "$signed"
