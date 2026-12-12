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
[[ $host =~ ^[a-zA-Z0-9][a-zA-Z0-9.-]*$ && $bind =~ ^[0-9]+(\.[0-9]+){3}$ &&
   $prefix =~ ^[1-5][0-9]{2}$ ]] || { echo 'Expected: prepare.sh [hostname] [bind-IPv4] [3-digit port prefix]' >&2; exit 1; }
jwt=$(openssl rand -hex 32)
admission=$(openssl rand -hex 32)
mkdir -m 700 -p client state/{signal,api,conf,record,uploads,log,postgres}
chmod 644 init-db.sql
(
    set -C
    printf 'LP_HOST=%s\nLP_BIND=%s\nLP_PREFIX=%s\nLP_JWT_KEY=%s\nLP_ADMISSION_KEY=%s\n' \
        "$host" "$bind" "$prefix" "$jwt" "$admission" >.env
    printf 'COMPOSE_PROJECT_NAME=lumapier-%s\n' "$prefix" >>.env
    printf 'LP_PG_ADMIN=%s\nLP_PG_PASSWORD=%s\n' "$(openssl rand -hex 32)" "$(openssl rand -hex 32)" >>.env
)
echo 'Ready. Start with docker compose up -d --wait in this directory.'
