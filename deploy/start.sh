#!/usr/bin/env bash
set -euo pipefail
umask 077
cd /app
if [[ ${RUSTDESK_API_DB_TYPE:-} == postgresql && -e data/rustdeskapi.db ]]; then
    echo 'Found existing SQLite data. Migrate it before starting PostgreSQL.' >&2
    exit 1
fi
if [[ ! -s conf/config.yaml ]]; then
    if [[ -e data/rustdeskapi.db ]]; then
        echo 'Missing persistent configuration. Restore the matching backup.' >&2
        exit 1
    fi
    cp -R /opt/defaults/. conf/
fi
if [[ ! -s /data/id_ed25519 && ( -e /data/id_ed25519.pub || -e /data/db_v2.sqlite3 ) ]]; then
    echo 'Restore the missing server identity before starting.' >&2
    exit 1
fi

children=()
finish() {
    trap - EXIT INT TERM
    for pid in "${children[@]}"; do kill -TERM "$pid" 2>/dev/null || true; done
    wait || true
}
trap finish EXIT
trap 'exit 0' INT TERM

# Start the ID server first so all three processes use the same persistent identity.
(cd /data && exec env RUSTDESK_API_RUSTDESK_API_SERVER=http://127.0.0.1:21114 \
    hbbs -k _ --must-login Y -r "$RUSTDESK_API_RUSTDESK_RELAY_SERVER") &
children+=("$!")
for attempt in {1..60}; do
    [[ -s /data/id_ed25519.pub && -s /data/id_ed25519 ]] && break
    kill -0 "${children[0]}" || exit 1
    sleep 0.5
done
[[ -s /data/id_ed25519.pub && -s /data/id_ed25519 ]] || exit 1
(cd /data && exec env RUSTDESK_API_RUSTDESK_API_SERVER=http://127.0.0.1:21114 hbbr -k _) &
children+=("$!")
./rustdesk-console -c ./conf/config.yaml &
children+=("$!")
wait -n "${children[@]}" || exit $?
exit 1
