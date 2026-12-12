"""Disposable webhook receiver for a private QA network. Never publish its port."""

import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer
from ipaddress import ip_address
import json
import secrets
import socket
from urllib.parse import urlsplit


HOST = "lumapier-qa-notify"
PORT = 8080
ORIGIN = f"http://{HOST}:{PORT}"


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        try:
            length = int(self.headers.get("Content-Length", "0"))
            event = json.loads(self.rfile.read(length)) if 0 < length <= 8192 else None
        except ValueError:
            event = None
        valid = (isinstance(event, dict) and event.get("test") is True
                 and event.get("event_type") == self.headers.get("X-RustDesk-Event") == "webhook.test"
                 and event.get("event_id") and event["event_id"] == self.headers.get("X-RustDesk-Event-Id"))
        if not valid or self.path not in ("/ok", "/reject"):
            self.send_error(400)
            return
        rejected = self.path == "/reject"
        body = b"qa-response-only" if rejected else b""
        self.send_response(503 if rejected else 204)
        if rejected:
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def verify_notifications(qa):
    target = urlsplit(qa.url)
    check(qa.initialized_here and target.scheme == "http" and target.hostname == "127.0.0.1"
          and target.port and target.port >= 22000, "Requires a newly initialized, forwarded QA instance")
    name = "notify-" + secrets.token_hex(4)
    rule = {"name": name, "channel": "webhook", "url": ORIGIN + "/ok", "enabled": False}
    result = qa.admin("webhook/subscriptions", rule)
    subscription = result["id"]
    query = "webhook/deliveries?summary=true&page_size=1"
    saved = f"{query}&subscription_id={subscription}"
    try:
        check(subscription > 0 and not result["enabled"], "Expected a disabled QA rule")
        for _ in range(2):
            qa.admin("webhook/subscription/test", {"id": subscription})
        draft = dict(rule, url=ORIGIN + "/reject")
        error = qa.request("/api/admin/webhook/subscription/test", {"config": draft}, admin=True)
        check(error["code"] == 101, "Rejected test was incorrectly acknowledged")
        failed = qa.admin(query + "&status=failed")["list"][0]
        check(failed["subscription_id"] == 0 and failed["status"] == "failed"
              and failed["status_code"] == 503 and failed["error"] == "http"
              and failed["attempt"] == 1 and failed["next_retry_at"] is None
              and failed["delivered_at"] > 0, "Draft failure status or retry state missing")
        check(qa.admin(saved + "&status=failed")["total"] == 0, "Draft failure matched a saved rule")
        first = qa.admin(saved + "&status=success")
        second = qa.admin(saved + "&status=success&page=2")
        older = second["list"][0]
        check(first["total"] == second["total"] == 2 and first["list"][0]["id"] > older["id"]
              and older["subscription_name"] == name and older["status_code"] == 204
              and older["created_at"] and older["error"] == "", "Missing successful notification history")
        for row in (failed, older):
            check(set(row) == {"id", "subscription_id", "subscription_name", "channel", "event_id",
                               "event_type", "status", "status_code", "attempt", "error", "delivered_at",
                               "next_retry_at", "created_at", "updated_at"}
                  and "qa-response-only" not in json.dumps(row), "Unexpected notification summary fields")
    finally:
        qa.admin("webhook/subscription/delete", {"id": subscription})
    after = qa.admin(saved)
    check(after["total"] == 2 and after["list"][0]["subscription_name"] is None,
          "Removing the subscription changed notification history")
    print("PASS  isolated webhook receipts, failed draft, filtered pages and summary after deletion", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serve", action="store_true", required=True)
    parser.parse_args()
    check(socket.gethostname() == HOST and ip_address(socket.gethostbyname(HOST)).is_private,
          "Run only as lumapier-qa-notify in the private QA network")
    with HTTPServer((HOST, PORT), Receiver) as server:
        print("READY", flush=True)
        server.serve_forever()
