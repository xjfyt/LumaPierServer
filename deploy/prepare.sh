#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$0")"
if [[ -e .env || -e state ]]; then
    echo 'This directory is already initialized. Preserve .env and state together.' >&2
    exit 1
fi
host=${1:-127.0.0.1}
bind=${2:-127.0.0.1}
prefix=${3:-211}
ipv4() {
    local part
    local -a parts
    [[ $1 =~ ^[0-9]+(\.[0-9]+){3}$ ]] || return 1
    IFS=. read -ra parts <<< "$1"
    for part in "${parts[@]}"; do
        [[ $part =~ ^(0|[1-9][0-9]{0,2})$ && $part -le 255 ]] || return 1
    done
}
hostname_or_ipv4() {
    local label
    local -a labels
    if [[ $1 =~ ^[0-9.]+$ ]]; then ipv4 "$1"; return; fi
    [[ ${#1} -le 253 && $1 =~ ^[a-zA-Z0-9.-]+$ && $1 != *. ]] || return 1
    IFS=. read -ra labels <<< "$1"
    for label in "${labels[@]}"; do
        [[ $label =~ ^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$ ]] || return 1
    done
}
[[ $# -le 3 && $prefix =~ ^[1-5][0-9]{2}$ ]] && hostname_or_ipv4 "$host" && ipv4 "$bind" ||
    { echo 'Expected: prepare.sh [hostname] [bind-IPv4] [3-digit port prefix]' >&2; exit 1; }
image=
if [[ -e image.txt ]]; then
    image=$(cat image.txt)
    [[ $image =~ ^lumapier-server:[0-9a-f]{12}-(amd64|arm64)$ ]] ||
        { echo 'Invalid offline image tag.' >&2; exit 1; }
fi
jwt=$(openssl rand -hex 32)
admission=$(openssl rand -hex 32)
pg_admin=$(openssl rand -hex 32)
pg_password=$(openssl rand -hex 32)
uid=$(id -u)
gid=$(id -g)
# Docker refuses a per-container quota above the host CPU count.
cores=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || printf '1')
[[ $cores =~ ^[1-9][0-9]*$ ]] || cores=1
mkdir -m 700 -p client state/{signal,api,conf,record,uploads,log,postgres}
chmod 644 init-db.sql
(
    set -C
    printf 'LP_HOST=%s\nLP_BIND=%s\nLP_PREFIX=%s\nLP_JWT_KEY=%s\nLP_ADMISSION_KEY=%s\n' \
        "$host" "$bind" "$prefix" "$jwt" "$admission" >.env
    printf 'COMPOSE_PROJECT_NAME=lumapier-%s\n' "$prefix" >>.env
    printf 'LP_UID=%s\nLP_GID=%s\n' "$uid" "$gid" >>.env
    if ((cores < 4)); then printf 'LP_APP_CPUS=%s\n' "$cores" >>.env; fi
    if ((cores < 2)); then printf 'LP_DB_CPUS=%s\n' "$cores" >>.env; fi
    printf 'LP_PG_ADMIN=%s\nLP_PG_PASSWORD=%s\n' "$pg_admin" "$pg_password" >>.env
    if [[ -n $image ]]; then printf 'LP_IMAGE=%s\n' "$image" >>.env; fi
)
echo 'Ready. Start with docker compose up -d --wait in this directory.'
