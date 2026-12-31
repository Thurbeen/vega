#!/usr/bin/env bash
set -euo pipefail

usage="usage: check-apk-certificate.sh <apk> <sha-256 of the certificate>"
apk="${1:?$usage}"
certificate="${2:?$usage}"
found=$("$ANDROID_HOME/build-tools/37.0.0/apksigner" verify --print-certs "$apk" | sed -n 's/^.*certificate SHA-256 digest: //p')
if [ "$found" != "$certificate" ]; then
  echo "signed by $found, and phones expect $certificate" >&2
  exit 1
fi
