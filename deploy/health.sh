#!/usr/bin/env bash
set -euo pipefail
if ! { exec 3<>/dev/tcp/127.0.0.1/21114; } 2>/dev/null; then
    echo 'API is not listening on 21114.'
    exit 1
fi
printf 'GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n' >&3
if ! read -r -t 3 status <&3 || [[ $status != "HTTP/1.1 200 "* ]]; then
    echo 'API health endpoint did not return HTTP 200.'
    exit 1
fi
for port in 21116 21117; do
    if ! (exec 4<>/dev/tcp/127.0.0.1/"$port") 2>/dev/null; then
        echo "Signal service is not listening on $port."
        exit 1
    fi
done
