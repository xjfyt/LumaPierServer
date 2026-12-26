#!/usr/bin/env bash
# Run only on the main-branch release runner. Use the actual staged Linux x64
# executable, a fresh container from its paired PostgreSQL image and synthetic rows.
set -euo pipefail
umask 077
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${GITHUB_REPOSITORY:-} == xjfyt/LumaPierServer &&
   ${GITHUB_REF:-} == refs/heads/main && ${GITHUB_SHA:-} == "$(git rev-parse HEAD)" ]]
repo=$PWD
work=$(mktemp -d "$RUNNER_TEMP/desktop-upgrade.XXXXXXXX")
release=$RUNNER_TEMP/lumapier-release/release
previous=e21e2fa5f8240b174bc43edc91155b1d6de2ac90
revision=$(jq -er '.runs.images.commit' "$release/BUILDINFO.json")
git merge-base --is-ancestor "$previous" "$revision"
[[ $(docker version --format '{{.Server.Os}}/{{.Server.Arch}}') == linux/amd64 ]]
name=LumaPier-Server-linux-amd64
(cd "$release" && sha256sum --strict --check "$name.tar.gz.sha256")
tar --no-same-owner --no-same-permissions -C "$work" -xzf "$release/$name.tar.gz"
package=$work/$name
[[ $(cat "$package/REVISION") == "$revision" ]]
grep -Fq '/api/desktop/live' "$package/deploy/nginx.conf.example"
(cd "$package" && sha256sum --strict --check images.tar.gz.sha256)
docker image load --input "$package/images.tar.gz"
image=$(cat "$package/deploy/image.txt")
[[ $image == "lumapier-server:${revision:0:12}-amd64" ]]

mkdir "$work/old" "$work/current"
git archive "$previous" | tar -x -C "$work/old"
(
    cd "$work/old"
    pnpm --dir web install --frozen-lockfile
    pnpm --dir web run build
    CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTDESK_CONSOLE_BUILD_REVISION="$previous" \
        cargo build --locked -p rustdesk-console --bin rustdesk-console
)
python3 -m venv "$work/qa"
python=$work/qa/bin/python
"$python" -m pip install --disable-pip-version-check requests==2.34.2 websockets==15.0.1 tzdata

api_pid=
db=
container=
stop_api() {
    if [[ -n $api_pid ]]; then
        kill "$api_pid" 2>/dev/null || true
        wait "$api_pid" || true
        api_pid=
    fi
}
cleanup() {
    stop_api
    if [[ -n $db ]]; then docker stop --timeout 5 "$db" >/dev/null || true; fi
    if [[ -n $container ]]; then docker rm "$container" >/dev/null || true; fi
}
trap cleanup EXIT
container=$(docker create --pull never "$image")
docker cp "$container:/app/rustdesk-console" "$work/current/rustdesk-console"
docker cp "$container:/opt/defaults" "$work/current/conf"
mkdir "$work/current/data" "$work/current/runtime"
# PostgreSQL reads this credential-free template as a non-root container user.
chmod 644 "$package/deploy/init-db.sql"
export POSTGRES_PASSWORD LP_PG_PASSWORD RUSTDESK_API_JWT_KEY
POSTGRES_PASSWORD=$(openssl rand -hex 32)
LP_PG_PASSWORD=$(openssl rand -hex 32)
RUSTDESK_API_JWT_KEY=$(openssl rand -hex 32)
for value in "$POSTGRES_PASSWORD" "$LP_PG_PASSWORD" "$RUSTDESK_API_JWT_KEY"; do
    echo "::add-mask::$value"
done
unset value
db=$(docker run --pull never -d --rm -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD -e LP_PG_PASSWORD \
    --mount "type=bind,src=$package/deploy/init-db.sql,dst=/docker-entrypoint-initdb.d/10-lumapier.sql,readonly" \
    postgres:17.10-alpine)
export RUSTDESK_API_DB_TYPE=postgresql RUSTDESK_API_POSTGRESQL_USER=lumapier
export RUSTDESK_API_POSTGRESQL_HOST=127.0.0.1 RUSTDESK_API_POSTGRESQL_SSLMODE=disable
export RUSTDESK_API_POSTGRESQL_PASSWORD=$LP_PG_PASSWORD
unset POSTGRES_PASSWORD LP_PG_PASSWORD
mapping=$(docker port "$db" 5432/tcp)
[[ $mapping =~ ^127\.0\.0\.1:[0-9]+$ ]]
export RUSTDESK_API_POSTGRESQL_PORT=${mapping##*:}
for attempt in {1..60}; do
    if docker exec "$db" pg_isready -q -h 127.0.0.1 -U lumapier -d lumapier; then break; fi
    [[ $attempt != 60 ]] || exit 1
    sleep 1
done

sql() {
    docker exec "$db" psql -XqAt -v ON_ERROR_STOP=1 -U lumapier -d "$1" -c "$2"
}
start_api() {
    local dir=$1 binary=$2 expected=$3 port=$4
    export RUSTDESK_API_POSTGRESQL_DBNAME=$5 RUSTDESK_API_GIN_API_ADDR="127.0.0.1:$port"
    (cd "$dir" && exec "$binary" -c conf/config.yaml) >"$work/api-$port.log" 2>&1 &
    api_pid=$!
    curl --noproxy 127.0.0.1 -fsS --retry 30 --retry-connrefused --retry-delay 1 --max-time 4 \
        "http://127.0.0.1:$port/health" -o "$work/health.json"
    kill -0 "$api_pid"
    jq -e --arg rev "$expected" '.status=="ok" and .database.status=="ok" and .revision==$rev' \
        "$work/health.json" >/dev/null
}
copy_db() {
    docker exec "$db" createdb -U postgres -O lumapier "$2"
    docker exec "$db" pg_dump -U lumapier -Fc "$1" |
        docker exec -i "$db" pg_restore --exit-on-error --no-owner --no-privileges -U lumapier -d "$2"
}
# Keep row-level comparisons off the runner log, including synthetic identifiers.
directory_digest() {
    sql "$1" 'SELECT jsonb_build_array(
      (SELECT jsonb_agg(jsonb_build_array(id,status,group_id,is_admin) ORDER BY id) FROM users),
      (SELECT jsonb_agg(jsonb_build_array(row_id,id,user_id,group_id) ORDER BY row_id) FROM peers),
      (SELECT jsonb_agg(to_jsonb(d) ORDER BY user_id,peer_row_id) FROM device_preferences d),
      (SELECT jsonb_agg(to_jsonb(m) ORDER BY user_id,source_row_id) FROM device_preference_imports m),
      (SELECT jsonb_agg(jsonb_build_array(id,user_id,client,user_token_id,is_deleted) ORDER BY id) FROM login_logs)
    )' | sha256sum
}
verify_directory() {
    local after
    after=$(directory_digest upgraded)
    [[ $after == "$before" ]]
}
verify_migration() {
    verify_directory
    sql upgraded "SELECT (SELECT max(version)=298 AND count(*) FILTER (WHERE version=298)=1 FROM versions)
      AND NOT EXISTS (SELECT FROM desktop_devices)
      AND EXISTS (SELECT FROM pg_constraint WHERE conrelid='desktop_devices'::regclass
        AND confrelid='users'::regclass AND contype='f' AND confdeltype='c')
      AND (SELECT count(*)=3 FROM pg_index WHERE indisvalid AND indisready AND
       ((indrelid='desktop_devices'::regclass AND indisunique AND indexrelid IN
          ('uq_desktop_installation'::regclass,'uq_desktop_code'::regclass)) OR
        (indrelid='login_logs'::regclass AND indexrelid='idx_login_logs_session'::regclass)))" | grep -qx t
}

echo 'Preparing independent database from the last schema-297 revision'
start_api "$work/old" ./target/debug/rustdesk-console "$previous" 25114 lumapier
LUMAPIER_DIRECTORY_QA=isolated-postgresql "$python" -B "$work/old/tools/smoke_device_directory.py" --empty-qa-port 25114
stop_api
sql lumapier "SELECT (SELECT max(version)=297 FROM versions) AND to_regclass('public.desktop_devices') IS NULL
    AND (SELECT count(*)=3 FROM users) AND (SELECT count(*)=2 AND count(DISTINCT user_id)=1 FROM peers)
    AND (SELECT count(*)=2 AND min(d.version)=1 AND max(d.version)=2 FROM device_preferences d
      JOIN peers p ON p.row_id=d.peer_row_id AND p.user_id=d.user_id JOIN users u ON u.id=d.user_id)
    AND EXISTS(SELECT FROM login_logs)" | grep -qx t
before=$(directory_digest lumapier)
copy_db lumapier upgraded
verify_directory
echo 'PASS  PostgreSQL 297 fixture and restored copy with 3 users, 2 peers and 2 preferences'
for port in 25115 25116; do
    start_api "$work/current" ./rustdesk-console "$revision" "$port" upgraded
    verify_migration
    stop_api
done
echo 'PASS  schema 297 to 298, existing rows, empty installation directory, indexes and restart'

docker exec "$db" createdb -U postgres -O lumapier desktops
start_api "$work/current" ./rustdesk-console "$revision" 25117 desktops
LUMAPIER_DESKTOP_QA=isolated-postgresql "$python" -B "$repo/tools/smoke_desktop.py" --empty-qa-port 25117
stop_api
sql desktops "SELECT count(*)=4 AND count(DISTINCT code)=4 AND count(DISTINCT user_id)=2
    AND count(*) FILTER (WHERE favorite AND version=2)=1 FROM desktop_devices" | grep -qx t
desktop_digest() {
    sql "$1" 'SELECT jsonb_agg(to_jsonb(d) ORDER BY row_id) FROM desktop_devices d' | sha256sum
}
saved=$(desktop_digest desktops)
copy_db desktops restored
start_api "$work/current" ./rustdesk-console "$revision" 25118 restored
restored=$(desktop_digest restored)
[[ $restored == "$saved" ]]
stop_api
echo 'PASS  packaged server, desktop protocol, 4 registered installations and restored preferences'
