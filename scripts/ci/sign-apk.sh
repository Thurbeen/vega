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
found=$("$tools/apksigner" verify --print-certs "$private/signed.apk" | sed -n 's/^.*certificate SHA-256 digest: //p')
if [ "$found" != "$certificate" ]; then
  echo "signed by $found, and phones expect $certificate" >&2
  exit 1
fi
mkdir -p "$(dirname "$signed")"
mv "$private/signed.apk" "$signed"
