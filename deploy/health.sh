#!/usr/bin/env bash
set -euo pipefail
exec 3<>/dev/tcp/127.0.0.1/21114
printf 'GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n' >&3
read -r -t 3 status <&3
[[ $status == "HTTP/1.1 200 "* ]]
for port in 21116 21117; do
    (exec 4<>/dev/tcp/127.0.0.1/"$port")
done
