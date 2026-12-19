#!/usr/bin/env bash
# Only run on a fresh CI machine with Docker and an empty runner temp directory.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
repo=$PWD
scripts=$(realpath "${1:?Pass the checked-out RustDesk res directory}")
arch=$(docker version --format '{{.Server.Arch}}')
[[ $arch == amd64 || $arch == arm64 ]]
name=LumaPier-Server-linux-$arch
revision=$(git rev-parse HEAD)
[[ ${GITHUB_ACTIONS:-} == true && ${GITHUB_SHA:-} == "$revision" ]] ||
    { echo "Use the image workflow on a disposable runner." >&2; exit 1; }
unset LP_IMAGE LP_UID LP_GID COMPOSE_PROJECT_NAME COMPOSE_FILE
work=$(mktemp -d "$RUNNER_TEMP"/lumapier-roundtrip-XXXXXXXX)
(cd release-packages && sha256sum --check "$name.tar.gz.sha256")
tar -C "$work" -xzf "release-packages/$name.tar.gz"
cd "$work/$name"
[[ $(cat REVISION) == "$revision" && ! -e deploy/.env && ! -e deploy/state && ! -e deploy/client ]]
python3 - <<'PY'
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit

root = Path.cwd().resolve()
for page in [root / 'README.md', *root.glob('docs/**/*.md')]:
    text = page.read_text(encoding='utf-8')
    if page.name == 'README.md':
        assert re.findall(r'^## ([^、\n]+)、', text, re.M) == ['一', '二']
    for link in re.findall(r'\]\(([^)\s]+)\)', text):
        url = urlsplit(link)
        if not url.scheme and url.path:
            target = (page.parent / unquote(url.path)).resolve()
            assert target.is_relative_to(root) and target.is_file(), (page.name, link)
print('PASS  offline guide, screenshots and configuration links')
PY
sha256sum --check images.tar.gz.sha256
docker image load --input images.tar.gz
app=$(cat deploy/image.txt)
[[ $app == "lumapier-server:${revision:0:12}-$arch" ]]
[[ $(docker image inspect "$app" --format '{{index .Config.Labels "org.opencontainers.image.revision"}}') == "$revision" ]]
[[ $(docker image inspect "$app" --format '{{index .Config.Labels "io.lumapier.hbbs.routing-sha256"}}') == 4b64b3633fa3889e3cbb08441359927909153ccd473359782a6aba25c8660ecb ]]
for image in "$app" postgres:17.10-alpine; do
    [[ $(docker image inspect "$image" --format '{{.Os}}/{{.Architecture}}') == "linux/$arch" ]]
done

cd deploy
bash prepare.sh 127.0.0.1 127.0.0.1 321
export LP_APP_CPUS=1.5 LP_DB_CPUS=0.75 LP_APP_MEMORY=320m LP_DB_MEMORY=256m
docker compose config --quiet
mail=
notify=
cleanup() {
    if [[ -n $notify ]]; then docker stop --timeout 5 "$notify" >/dev/null || true; fi
    if [[ -n $mail ]]; then docker stop --timeout 5 "$mail" >/dev/null || true; fi
    docker compose down --timeout 20
}
wait_for_stack() {
    if docker compose up --pull never -d --wait --wait-timeout 120; then
        return
    fi
    docker compose ps --all --format 'table {{.Service}}\t{{.Status}}' >&2 || true
    local container
    container=$(docker compose ps --all --quiet lumapier) || return 1
    if [[ -n $container ]]; then
        docker inspect --format 'application: {{.State.Status}}, exit={{.State.ExitCode}}, restarts={{.RestartCount}}{{with .State.Health}}, health={{.Status}}{{range .Log}}{{printf "\nprobe %d: %s" .ExitCode .Output}}{{end}}{{end}}' "$container" >&2 || true
        docker logs --tail 80 "$container" 2>&1 |
            grep -Ex 'ID server exited before writing its identity, status [0-9]+\.|(ID server|Relay server|API|A supervised process) exited with status [0-9]+\.|[a-z-]+: error while loading shared libraries: [a-zA-Z0-9_.+-]+: cannot open shared object file: No such file or directory' >&2 || true
    fi
    return 1
}
trap cleanup EXIT
wait_for_stack
[[ $(docker inspect --format '{{.HostConfig.NanoCpus}}/{{.HostConfig.Memory}}' "$(docker compose ps -q lumapier)") == '1500000000/335544320' ]]
[[ $(docker inspect --format '{{.HostConfig.NanoCpus}}/{{.HostConfig.Memory}}' "$(docker compose ps -q postgres)") == '750000000/268435456' ]]
echo 'PASS  small host CPU and memory limits'
[[ $(docker inspect --format '{{.Config.User}}' "$(docker compose ps -q lumapier)") == "$(id -u):$(id -g)" ]]
[[ $(docker inspect --format '{{len .HostConfig.PortBindings}}' "$(docker compose ps -q postgres)") == 0 ]]
mailpit=axllent/mailpit@sha256:e8e223dffcee725fc0e54371980e4c640a8994bcc38426a381f71988ef0749ec
mail=$(docker run -d --rm --network lumapier-321_default --network-alias lumapier-qa-mail "$mailpit")
notify=$(docker run -d --rm --network lumapier-321_default --network-alias lumapier-qa-notify \
    --hostname lumapier-qa-notify --user 65534:65534 --read-only --cap-drop ALL --memory 128m \
    --mount "type=bind,src=$repo/tools/smoke_notifications.py,dst=/qa.py,readonly" \
    python:3.12-slim python -Bu /qa.py --serve)
for _ in {1..30}; do
    if docker logs "$notify" | grep -qx READY; then break; fi
    sleep 1
done
docker logs "$notify" | grep -qx READY
python3 -B "$repo/tools/smoke_console.py" --empty-qa-port 32114 --rustdesk-res "$scripts" \
    --qa-mail-sink --qa-notification-sink
python3 - <<'PY'
import gzip, json, os, re, urllib.request
def get(path):
    with urllib.request.urlopen('http://127.0.0.1:32114'+path, timeout=10) as response:
        return response.read()
health = json.loads(get('/health'))
assert health['revision'] == os.environ['GITHUB_SHA']
assert health['database']['status'] == 'ok' and health['uptime_seconds'] > 0
with urllib.request.urlopen('http://127.0.0.1:32114/api/client-health', timeout=5) as response:
    assert response.status == 200 and response.headers.get('Cache-Control') == 'no-store'
    assert json.load(response) == {'status': 'ok', 'database': {'status': 'ok'}}
print('PASS  minimal client health response without build metadata')
assert re.search(rb'^rustdesk_console_uptime_seconds [1-9]\d*$', get('/metrics'), re.M)
connect = get('/webclient/')
assert b'connect-root' in connect and b'/webclient/ui/assets/' in connect
assert b'guest-viewer' in get('/webclient/viewer.html')
assert b'main.dart.js' in get('/webclient/index.html')
assert len(get('/webclient/main.dart.js')) > 100000
print('PASS  image revision, uptime, metrics, embedded browser client')
root = 'http://127.0.0.1:32114/_admin/'
with urllib.request.urlopen(root, timeout=10) as page:
    assert 'no-cache' in page.headers.get('Cache-Control', '')
    paths = re.findall(r'(?:src|href)="/_admin/(assets/[^"]+\.(?:js|css))"', page.read().decode())
assert all(any(p.endswith(ext) for p in paths) for ext in ('.js', '.css'))
for path in paths:
    def load(encoding):
        request = urllib.request.Request(root + path, headers={'Accept-Encoding': encoding})
        with urllib.request.urlopen(request, timeout=10) as response:
            assert 'immutable' in response.headers.get('Cache-Control', '')
            assert 'accept-encoding' in ','.join(response.headers.get_all('Vary', [])).lower()
            return response.headers.get('Content-Encoding'), response.read()
    kind, original = load('gzip;q=0, identity')
    assert not kind
    kind, packed = load('br, gzip')
    assert kind == 'gzip' and gzip.decompress(packed) == original and len(packed) < len(original)
print('PASS  cache policy and byte-identical gzip delivery of console JS and CSS')
PY
verify_counts() {
    docker compose exec -T postgres psql -X -v ON_ERROR_STOP=1 -U lumapier -d lumapier -Atc \
        'SELECT (SELECT count(*) FROM users), (SELECT count(*) FROM peers),
                (SELECT count(*) FROM audit_conns), (SELECT count(*) FROM audit_files),
                (SELECT count(*) FROM audit_alarms);' </dev/null
}
before=$(verify_counts)
[[ $before =~ ^[1-9][0-9]*(\|[1-9][0-9]*){4}$ ]]
strategy_digest() {
    docker compose exec -T postgres psql -X -v ON_ERROR_STOP=1 -U lumapier -d lumapier -Atc \
        'SELECT peer_row_id, managed_keys, offered_revision, reported_current, changed_at
           FROM strategy_delivery ORDER BY peer_row_id' </dev/null | sha256sum
}
delivery_before=$(strategy_digest)
[[ $delivery_before != "$(sha256sum </dev/null)" ]]
mkdir -m 700 -p backups
(
    flock -n 9
    if message=$(bash backup.sh 9<&- 2>&1); then
        echo "Competing backup was not refused" >&2
        exit 1
    fi
    [[ $message == 'Another backup is running.' ]]
) 9<backups
[[ ! -e state/log/deployment-backup.json ]]
bash backup.sh
archive=(backups/*.tar.gz)
[[ ${#archive[@]} == 1 ]]
python3 - "${archive[0]}" <<'PY'
from datetime import datetime, timezone
import json
from pathlib import Path
import sys
summary = json.loads(Path("state/log/deployment-backup.json").read_text())
assert set(summary) == {"finished_at", "bytes"}
assert datetime.fromisoformat(summary["finished_at"]).tzinfo == timezone.utc
assert summary["bytes"] == Path(sys.argv[1]).stat().st_size > 0
print('PASS  PostgreSQL backup checksum, completion time and archive size')
PY
python3 restore.py "${archive[0]}" "$work/restored"
[[ ! -e "$work/restored/state/log/deployment-backup.json" ]]
cmp state/signal/id_ed25519.pub "$work/restored/state/signal/id_ed25519.pub"
cleanup
trap - EXIT
mail=
notify=
cd "$work/restored"
trap cleanup EXIT
wait_for_stack
[[ $(verify_counts) == "$before" ]]
[[ $(strategy_digest) == "$delivery_before" ]]
echo "PASS  restored strategy delivery keys, revisions and timestamps"
curl -fsS http://127.0.0.1:32114/api/admin/setup/status |
    python3 -c 'import json,sys; assert json.load(sys.stdin)["data"]["initialized"]'
echo "PASS  restored accounts, devices, connection/file/alarm audits, public key and admin state"

if [[ $arch == amd64 ]]; then
    cleanup
    trap - EXIT
    mail=
    mkdir "$work/browser"
    tar -C "$work/browser" -xzf "$repo/release-packages/$name.tar.gz" "$name/deploy"
    cd "$work/browser/$name/deploy"
    bash prepare.sh 127.0.0.1 127.0.0.1 331
    trap cleanup EXIT
    wait_for_stack
    bash backup.sh
    backup_bytes=$(stat -c %s backups/*.tar.gz)
    # A failed archiver must leave the last verified summary and the service available.
    cp state/log/deployment-backup.json "$work/verified.json"
    mkdir "$work/failed-archiver"
    printf '#!/bin/sh\nexit 70\n' > "$work/failed-archiver/tar"
    chmod 700 "$work/failed-archiver/tar"
    if PATH="$work/failed-archiver:$PATH" bash backup.sh; then exit 1; fi
    cmp "$work/verified.json" state/log/deployment-backup.json
    grep -Fq '"stage":"archive"' state/log/deployment-backup-failure.json
    mail=$(docker run -d --rm --network lumapier-331_default --network-alias lumapier-qa-mail \
        --publish 127.0.0.1:38025:8025 "$mailpit")
    LUMAPIER_CONSOLE_QA=1 LUMAPIER_QA_MAILPIT=1 LUMAPIER_QA_BACKUP_BYTES="$backup_bytes" LUMAPIER_QA_FAILED_BACKUP=1 \
        node "$repo/tools/console-smoke/run.mjs"
    bash backup.sh
    [[ ! -e state/log/deployment-backup-failure.json ]]
    echo 'PASS  failed archive reported, previous success preserved, retry restored normal status'
fi

cleanup
trap - EXIT
mail=
mkdir "$work/soak"
tar -C "$work/soak" -xzf "$repo/release-packages/$name.tar.gz" "$name/deploy"
cd "$work/soak/$name/deploy"
bash prepare.sh 127.0.0.1 127.0.0.1 341
trap cleanup EXIT
wait_for_stack
LUMAPIER_SOAK_QA=isolated-postgresql python3 -B "$repo/tools/smoke_soak.py" --empty-qa-port 34114 --seconds 36
