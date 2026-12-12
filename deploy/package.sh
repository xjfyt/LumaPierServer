#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
[[ $(uname -m) == x86_64 ]] || { echo 'The bundled signal server targets Linux amd64.' >&2; exit 1; }
stage=$(mktemp -d)
builder=
cleanup() {
    if [[ -n $builder ]]; then docker rm -v "$builder" >/dev/null; fi
    rm -rf -- "$stage"
}
trap cleanup EXIT
image=${LP_IMAGE:-lumapier-server:local}
revision=${BUILD_REVISION:-$(git rev-parse --short HEAD 2>/dev/null || echo local)}
if [[ -n ${LP_BINARY:-} ]]; then
    cp "$LP_BINARY" "$stage/rustdesk-console"
else
    docker build --target builder --build-arg BUILD_REVISION="$revision" -t lumapier-console-builder:local .
    builder=$(docker create lumapier-console-builder:local)
    docker cp "$builder:/app/target/release/rustdesk-console" "$stage/rustdesk-console"
fi
if [[ -n ${LP_SIGNAL_ARCHIVE:-} ]]; then
    archive=$LP_SIGNAL_ARCHIVE
else
    archive="$stage/signal.tar.gz"
    curl -fLsS --retry 3 https://github.com/dockers-x/rustdesk-server/releases/download/v0.2.68/rustdesk-server-linux-amd64.tar.gz -o "$archive"
fi
printf '8032a82cf4326b6698eaaf73ca43f81dbb67b3fcf5e6aac234fcb5c2979b52f8  %s\n' "$archive" | sha256sum -c -
tar --no-same-owner -xzf "$archive" -C "$stage" hbbs hbbr rustdesk-utils
cp deploy/{Dockerfile,start.sh,health.sh} "$stage/"
mkdir -p "$stage/conf/admin"
cp conf/config.yaml "$stage/conf/"
cp conf/admin/hello.html "$stage/conf/admin/"
docker build --build-arg BUILD_REVISION="$revision" -t "$image" "$stage"
