#!/usr/bin/env bash
# Export a locally verified application image and PostgreSQL for a new installation.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
image=${LP_IMAGE:-lumapier-server:local}
postgres=postgres:17.10-alpine
platform=$(docker image inspect "$image" --format '{{.Os}}/{{.Architecture}}')
case "$platform" in
    linux/amd64|linux/arm64) arch=${platform#linux/} ;;
    *) echo "Unsupported application platform: $platform" >&2; exit 1 ;;
esac
revision=$(docker image inspect "$image" --format '{{index .Config.Labels "org.opencontainers.image.revision"}}')
[[ $revision =~ ^[0-9a-f]{40}$ && $(git rev-parse HEAD) == "$revision" ]] ||
    { echo 'Build from this checkout with BUILD_REVISION set to the full Git commit.' >&2; exit 1; }
[[ $(docker image inspect "$postgres" --format '{{.Os}}/{{.Architecture}}') == "$platform" ]] ||
    { echo "Load $postgres for $platform first." >&2; exit 1; }

tag="lumapier-server:${revision:0:12}-$arch"
if [[ $(docker image inspect "$tag" --format '{{.Id}}' 2>/dev/null || true) != "$(docker image inspect "$image" --format '{{.Id}}')" ]]; then
    if docker image inspect "$tag" >/dev/null 2>&1; then
        echo "Keep or rename the existing $tag before continuing." >&2
        exit 1
    fi
    docker tag "$image" "$tag"
fi
name="LumaPier-Server-linux-$arch"
mkdir -p release-packages
stage=$(mktemp -d release-packages/.bundle-XXXXXXXX)
trap 'rm -rf -- "$stage"' EXIT
bundle="$stage/$name"
mkdir "$bundle"
git archive "$revision" -- LICENSE deploy/{.gitattributes,.gitignore,prepare.sh,compose.yaml,init-db.sql,backup.sh,restore.py,install-client.sh} \
    deploy/nginx.conf.example docs/{02-getting-started/02-offline,03-config/01-network,03-config/02-proxy,05-maintenance/01-recovery,05-maintenance/02-operations}.md \
    docs/assets/{backup,backup-failure}.png | tar -x -C "$bundle"
printf '%s\n' "$tag" >"$bundle/deploy/image.txt"
printf '%s\n' "$revision" >"$bundle/REVISION"
printf '# LumaPierServer · Linux %s\n\n## 一、安装\n\n[离线部署与校验](docs/02-getting-started/02-offline.md) · [对应源码](https://github.com/xjfyt/LumaPierServer/tree/%s)\n\n## 二、维护\n\n[配置与巡检](docs/README.md) · [备份、升级和恢复](docs/05-maintenance/01-recovery.md)\n' "$arch" "$revision" >"$bundle/README.md"
printf '# LumaPierServer 离线手册\n\n## 一、首次部署\n\n[部署](02-getting-started/02-offline.md) · [配置](03-config/01-network.md) · [HTTPS 和 WSS](03-config/02-proxy.md)\n\n## 二、日常维护\n\n[巡检与容量](05-maintenance/02-operations.md) · [备份与恢复](05-maintenance/01-recovery.md)\n' >"$bundle/docs/README.md"
docker image save "$tag" "$postgres" | gzip -1 >"$bundle/images.tar.gz"
(cd "$bundle" && sha256sum images.tar.gz > images.tar.gz.sha256)
tar -C "$stage" -cf - "$name" | gzip -1 >"$stage/$name.tar.gz"
(cd "$stage" && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256")
mv "$stage/$name.tar.gz" "$stage/$name.tar.gz.sha256" release-packages/
echo "Created release-packages/$name.tar.gz and its SHA-256 checksum."
