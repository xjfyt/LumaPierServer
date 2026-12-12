#!/usr/bin/env bash
# Stop app writes for a consistent PostgreSQL dump and signal snapshot.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
[[ -s .env && -s state/signal/id_ed25519 && -s state/conf/config.yaml ]]
id=$(docker compose ps -q lumapier)
[[ -n $id && $(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/app/data"}}{{.Source}}{{end}}{{end}}' "$id") == "$(realpath state/api)" ]] ||
    { echo 'Select the project running this directory with COMPOSE_PROJECT_NAME.' >&2; exit 1; }
mkdir -m 700 -p backups
prefix="lumapier-$(date -u +%Y%m%dT%H%M%SZ)"
archive="$prefix.tar.gz"
db=$(docker compose ps -q postgres)
[[ -n $db && $(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/var/lib/postgresql/data"}}{{.Source}}{{end}}{{end}}' "$db") == "$(realpath state/postgres)" ]]
docker compose exec -T postgres test -s /var/lib/postgresql/data/PG_VERSION </dev/null
[[ ! -e backups/$archive && ! -e backups/$archive.partial ]]
work=$(mktemp -d backups/.dump-XXXXXXXX)
finish() {
    rm -f -- "$work/postgres.dump" "backups/$archive.partial"
    rmdir -- "$work"
    docker compose up -d --no-recreate --wait --wait-timeout 90 || exit 1
}
trap finish EXIT
docker compose stop lumapier
docker compose exec -T postgres pg_dump -Fc --no-privileges --no-owner -U lumapier -d lumapier </dev/null >"$work/postgres.dump"
docker compose exec -T postgres pg_restore --list <"$work/postgres.dump" >/dev/null
tar -czf "backups/$archive.partial" .env state/{signal,api,conf,record,uploads} -C "$work" postgres.dump
mv "backups/$archive.partial" "backups/$archive"
(cd backups && sha256sum "$archive" > "$archive.sha256")
echo "Created backups/$archive. Keep the archive private. It contains credentials."
