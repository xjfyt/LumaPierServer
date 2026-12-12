#!/usr/bin/env bash
# Import only the signed runtime package built by tools/lumapier-windows/build.ps1.
set -euo pipefail
umask 077
name=LumaPier-Windows-x64.zip
[[ $# == 1 && -f $1/$name && -f $1/$name.sha256 ]] || {
    echo "Provide the directory containing $name and its .sha256 file." >&2
    exit 1
}
from=$(realpath -- "$1")
cd "$(dirname "$0")"
mkdir -p -m 700 client
tmp=$(mktemp -d client/.incoming-XXXXXXXX)
trap 'rm -f -- "$tmp/$name" "$tmp/$name.sha256"; rmdir -- "$tmp"' EXIT
read -r checksum filename extra < "$from/$name.sha256" || [[ -n ${filename:-} ]]
[[ $checksum =~ ^[0-9a-fA-F]{64}$ && ${filename%$'\r'} == "$name" && -z $extra ]] || {
    echo "Unexpected checksum format." >&2
    exit 1
}
cp -- "$from/$name" "$tmp/$name"
printf '%s  %s\n' "${checksum,,}" "$name" > "$tmp/$name.sha256"
(cd "$tmp" && sha256sum -c "$name.sha256")
mv -fT -- "$tmp/$name" "client/$name"
mv -fT -- "$tmp/$name.sha256" "client/$name.sha256"
echo 'Package available. Only import builds from a trusted local source.'
