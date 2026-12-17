#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
platform=$(docker version --format '{{.Server.Os}}/{{.Server.Arch}}')
case "$platform" in
    linux/amd64)
        bundle=amd64
        machine=62
        sha=8032a82cf4326b6698eaaf73ca43f81dbb67b3fcf5e6aac234fcb5c2979b52f8
        ;;
    linux/arm64)
        bundle=arm64v8
        machine=183
        sha=35883885be5f9b9fe707a78d4e3c3b991df91e7a6e4adf0dc0d61c07683ad7d6
        ;;
    *) echo "Unsupported Docker platform: $platform" >&2; exit 1 ;;
esac
stage=$(mktemp -d)
builder=
cleanup() {
    if [[ -n $builder ]]; then docker rm -v "$builder" >/dev/null; fi
    rm -rf -- "$stage"
}
trap cleanup EXIT
image=${LP_IMAGE:-lumapier-server:local}
revision=${BUILD_REVISION:-$(git rev-parse HEAD 2>/dev/null || echo local)}
if [[ -n ${LP_BINARY:-} ]]; then
    cp "$LP_BINARY" "$stage/rustdesk-console"
else
    docker build --platform "$platform" --target builder --build-arg BUILD_REVISION="$revision" --iidfile "$stage/builder.id" .
    builder=$(docker create --platform "$platform" "$(cat "$stage/builder.id")")
    docker cp "$builder:/app/target/release/rustdesk-console" "$stage/rustdesk-console"
fi
if [[ -n ${LP_SIGNAL_ARCHIVE:-} ]]; then
    archive=$LP_SIGNAL_ARCHIVE
else
    archive="$stage/signal.tar.gz"
    curl -fLsS --retry 3 --connect-timeout 20 --max-time 300 \
        "https://github.com/dockers-x/rustdesk-server/releases/download/v0.2.68/rustdesk-server-linux-$bundle.tar.gz" -o "$archive"
fi
printf '%s  %s\n' "$sha" "$archive" | sha256sum -c -
tar --no-same-owner -xzf "$archive" -C "$stage" hbbr rustdesk-utils
# The upstream prebuilt hbbs only accepts the original three denials.
routing_sha=4b64b3633fa3889e3cbb08441359927909153ccd473359782a6aba25c8660ecb
docker build --platform "$platform" --build-arg ROUTING_SHA256="$routing_sha" \
    --output "type=local,dest=$stage" deploy/signal
for file in rustdesk-console hbbs hbbr rustdesk-utils; do
    if [[ $(od -An -tx1 -N6 "$stage/$file" | tr -d ' ') != 7f454c460201 ||
          $(od -An -tu2 -j18 -N2 "$stage/$file" | tr -d ' ') != "$machine" ]]; then
        echo "$file is not an ELF executable for $platform" >&2
        exit 1
    fi
done
cp deploy/{Dockerfile,start.sh,health.sh} "$stage/"
mkdir -p "$stage/conf/admin"
cp conf/config.yaml "$stage/conf/"
cp conf/admin/hello.html "$stage/conf/admin/"
chmod 755 "$stage/conf" "$stage/conf/admin"
chmod 644 "$stage/conf/config.yaml" "$stage/conf/admin/hello.html"
docker build --platform "$platform" --build-arg BUILD_REVISION="$revision" \
    --build-arg ROUTING_SHA256="$routing_sha" -t "$image" "$stage"
[[ $(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$image") == "$platform" ]]
docker run --rm --network none --platform "$platform" --entrypoint /bin/bash "$image" -euc '
    for executable in /usr/local/bin/hbbs /usr/local/bin/hbbr /app/rustdesk-console; do
        if ! "$executable" --version; then
            echo "Unable to start ${executable##*/} in the packaged image." >&2
            exit 1
        fi
    done
'
echo "Built $image for $platform at $revision."
