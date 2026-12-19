"""Validate the packaged Nginx example against an isolated loopback QA deployment."""
import argparse
import base64
import hashlib
import http.client
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
import time

HOST = "desk.example.org"


def check_site(context, port):
    def request(path, websocket=False, expected=200):
        headers = {"Host": HOST, "Connection": "close"}
        if websocket:
            key = base64.b64encode(os.urandom(16)).decode()
            headers.update({"Connection": "Upgrade", "Upgrade": "websocket",
                            "Sec-WebSocket-Key": key, "Sec-WebSocket-Version": "13"})
        with socket.create_connection(("127.0.0.1", port), timeout=5) as sock:
            with context.wrap_socket(sock, server_hostname=HOST) as client:
                head = "\r\n".join(f"{k}: {v}" for k, v in headers.items())
                client.sendall(f"GET {path} HTTP/1.1\r\n{head}\r\n\r\n".encode("ascii"))
                with http.client.HTTPResponse(client) as response:
                    response.begin()
                    assert response.status == (101 if websocket else expected), (path, response.status)
                    if path == "/api/client-health":
                        assert response.getheader("Cache-Control") == "no-store"
                    if websocket:
                        proof = (key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode("ascii")
                        assert response.getheader("Sec-WebSocket-Accept") == base64.b64encode(hashlib.sha1(proof).digest()).decode()
                        return
                    return response.read()

    assert json.loads(request("/api/client-health")) == {"status": "ok", "database": {"status": "ok"}}
    for path in ("/health", "/metrics"):
        request(path, expected=404)
    print("PASS  HTTPS client health without internal health or metrics")
    assert b"/_admin/assets/" in request("/_admin/")
    assert b"/webclient/ui/assets/" in request("/webclient/")
    for entry in ("/webclient/viewer.html", "/webclient/index.html"):
        assert b"/webclient-config/index.js" in request(entry)
    settings = request("/webclient-config/index.js").decode("utf-8")
    assert f"https://{HOST}" in settings
    for path in ["/ws/id", "/ws/relay"]:
        assert f"wss://{HOST}{path}" in settings
        request(path, websocket=True)
    print("PASS  HTTPS, embedded client settings, WSS ID and relay upgrades")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qa-prefix", type=int, required=True)
    args = parser.parse_args()
    if not __debug__ or not 300 <= args.qa_prefix <= 599 or os.geteuid() == 0:
        parser.error("Use a non-root Linux QA account, assertions enabled, and an isolated prefix (300–599)")
    example = (Path(__file__).resolve().parents[1] / "deploy/nginx.conf.example").read_text()
    with tempfile.TemporaryDirectory() as name:
        root = Path(name)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        site = example.replace("listen 443", f"listen 127.0.0.1:{port}").replace(
            f"/etc/nginx/certs/{HOST}/", f"{root}/").replace("127.0.0.1:211", f"127.0.0.1:{args.qa_prefix}")
        site = site.replace("192.0.2.0/24", "127.0.0.1/32").replace("192.0.2.0/28", "127.0.0.1/32")
        (root / "nginx.conf").write_text(
            "daemon off; master_process off; pid nginx.pid; error_log stderr; events {} http {\n"
            "access_log off; client_body_temp_path body; proxy_temp_path proxy; fastcgi_temp_path fastcgi;"
            "uwsgi_temp_path uwsgi; scgi_temp_path scgi;\n" + site + "\n}\n")
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                        "-keyout", "privkey.pem", "-out", "fullchain.pem", "-subj", f"/CN={HOST}",
                        "-addext", f"subjectAltName=DNS:{HOST}"], check=True, cwd=root, stderr=subprocess.PIPE)
        context = ssl.create_default_context(cafile=str(root / "fullchain.pem"))
        command = ["nginx", "-e", "stderr", "-p", name + "/", "-c", "nginx.conf"]
        subprocess.run([*command, "-t"], check=True, cwd=root)
        with subprocess.Popen(command, cwd=root, stdin=subprocess.DEVNULL) as server:
            try:
                for _ in range(50):
                    if server.poll() is not None:
                        sys.exit("Test proxy failed to start")
                    pid = root / "nginx.pid"
                    if pid.exists() and pid.read_text().strip() == str(server.pid):
                        break
                    time.sleep(0.1)
                else:
                    sys.exit("Test proxy startup timed out")
                check_site(context, port)
            finally:
                if server.poll() is None:
                    server.terminate()


if __name__ == "__main__":
    main()
