#!/usr/bin/env bash
# Stop app writes for a consistent PostgreSQL dump and signal snapshot.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
[[ -s .env && -s state/signal/id_ed25519 && -s state/conf/config.yaml ]]
command -v flock >/dev/null || { echo 'Install flock from util-linux before backing up.' >&2; exit 1; }
mkdir -m 700 -p backups
exec 9<backups
flock -n 9 || { echo 'Another backup is running.' >&2; exit 1; }
id=$(docker compose ps -q lumapier)
[[ -n $id && $(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/app/data"}}{{.Source}}{{end}}{{end}}' "$id") == "$(realpath state/api)" ]] ||
    { echo 'Select the project running this directory with COMPOSE_PROJECT_NAME.' >&2; exit 1; }
prefix="lumapier-$(date -u +%Y%m%dT%H%M%SZ)"
archive="$prefix.tar.gz"
db=$(docker compose ps -q postgres)
[[ -n $db && $(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/var/lib/postgresql/data"}}{{.Source}}{{end}}{{end}}' "$db") == "$(realpath state/postgres)" ]]
docker compose exec -T postgres test -s /var/lib/postgresql/data/PG_VERSION </dev/null
[[ ! -e backups/$archive && ! -e backups/$archive.partial && ! -e backups/$archive.sha256 ]]
work=$(mktemp -d backups/.dump-XXXXXXXX)
report=
restart=1
phase=stop
failure_file=state/log/deployment-backup-failure.json
record_failure() {
    local stamp
    stamp=$(date -u +%FT%TZ) || return 1
    report=$(mktemp state/log/.backup-failure-XXXXXXXX) || return 1
    printf '{"status":"failed","failed_at":"%s","stage":"%s"}\n' "$stamp" "$phase" >"$report" || return 1
    if [[ $EUID == 0 ]]; then chown --reference=state/log "$report" || return 1; fi
    mv -fT "$report" "$failure_file" || return 1
    report=
}
finish() {
    local result=$?
    if ((restart)); then
        if ! docker compose up -d --no-recreate --wait --wait-timeout 90; then
            phase=restart
            result=1
        fi
    fi
    if [[ -n $report ]]; then rm -f -- "$report" || result=1; fi
    rm -f -- "$work/postgres.dump" "backups/$archive.partial" || result=1
    rmdir -- "$work" || result=1
    if ((result)) && ! record_failure; then
        echo 'Unable to store the failed backup status. Check service health and storage.' >&2
        if [[ -n $report ]]; then rm -f -- "$report" || result=1; fi
    fi
    exit "$result"
}
trap finish EXIT
docker compose stop lumapier
phase=export
docker compose exec -T postgres pg_dump -Fc --no-privileges --no-owner -U lumapier -d lumapier </dev/null >"$work/postgres.dump"
docker compose exec -T postgres pg_restore --list <"$work/postgres.dump" >/dev/null
phase=archive
tar -czf "backups/$archive.partial" .env state/{signal,api,conf,record,uploads} -C "$work" postgres.dump
mv "backups/$archive.partial" "backups/$archive"
if docker compose up -d --no-recreate --wait --wait-timeout 90; then restart=0; fi
phase=checksum
(cd backups && sha256sum "$archive" > "$archive.sha256" && sha256sum --check "$archive.sha256")
echo "Created backups/$archive. Keep the archive private. It contains credentials."
phase=report
report=$(mktemp state/log/.deployment-backup-XXXXXXXX)
bytes=$(stat -c %s "backups/$archive")
printf '{"finished_at":"%s","bytes":%s}\n' "$(date -u +%FT%TZ)" "$bytes" >"$report"
if [[ $EUID == 0 ]]; then chown --reference=state/log "$report"; fi
mv -fT "$report" state/log/deployment-backup.json
report=
rm -f -- "$failure_file"
phase=cleanup
