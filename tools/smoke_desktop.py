"""Exercise four simulated desktops on an empty, disposable PostgreSQL installation.

Install the smoke_console.py dependencies plus websockets>=15. Forward the API
to a private loopback port, run once, then discard the test database.

LUMAPIER_DESKTOP_QA=isolated-postgresql python3 -B tools/smoke_desktop.py --empty-qa-port 35114

Only synthetic frames, events and LAN metadata are exchanged. The clients stay
on loopback and never connect to a candidate or invoke system desktop APIs.
"""

import argparse
import base64
import json
import os
import re
import secrets
import time
import uuid
from contextlib import ExitStack

from websockets.exceptions import InvalidStatus
from websockets.sync.client import connect

if __package__:
    from .smoke_console import Console, check
    from .smoke_device_directory import request
else:
    from smoke_console import Console, check
    from smoke_device_directory import request


# 2 x 2 solid grey test image, generated offline with a JPEG encoder.
JPEG = base64.b64decode(
    "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwc"
    "KDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAACAAIBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAAAP/EABQQAQAAAAAAAAAA"
    "AAAAAAAAAAD/2gAIAQEAAD8AP//Z"
)
MOVE = {"kind": "move", "x": 1234, "y": 4321}
REMEMBER = "/api/desktop/remember"
REGISTER = "/api/desktop/register"
DEVICES = "/api/desktop/devices"
PREFERENCE = "/api/desktop/preference"
PROFILE = {"height": 1080, "quality": 72, "fps": 30, "auto": True}
# This exercises envelope routing only. TLS validation is the client's job.
CANDIDATE = {
    "cert": base64.b64encode(b"mock-public-certificate").decode("ascii"),
    "addrs": ["192.168.80.4:55432"],
}


def expect_unauthorized(qa, token, path="/api/user/info", body=None):
    response = qa.http.request("GET" if body is None else "POST", qa.url + path,
                               headers={"Authorization": "Bearer " + token},
                               json=body, allow_redirects=False, timeout=5)
    check(response.status_code == 401, f"Expected HTTP 401 on {path}, got {response.status_code}")


def current_session(qa, token):
    sessions = request(qa, "/api/login-devices", token)["data"]
    current = [row for row in sessions if row["current"]]
    check(len(current) == 1, "Expected exactly one current desktop login")
    return current[0]


def remember(qa, original):
    before = current_session(qa, original)
    result = request(qa, REMEMBER, original, {})
    token = result.get("access_token")
    check(result.get("code") == 0 and isinstance(token, str) and token and token != original,
          "Desktop login was not rotated")
    expect_unauthorized(qa, original)
    after = current_session(qa, token)
    check(before["session_id"] == after["session_id"] and
          30 * 86400 <= after["expires_at"] - after["created_at"] <= 30 * 86400 + 120,
          "Expected a 30-day desktop session with the same inventory ID")
    # The saved session stays limited to the desktop, even for an administrator.
    request(qa, REMEMBER, token, {}, status=401)
    expect_unauthorized(qa, token, "/api/currentUser", {})
    expect_unauthorized(qa, token, "/api/peers")
    admin = qa.http.get(qa.url + "/api/admin/user/current", headers={"api-token": token},
                        allow_redirects=False, timeout=5)
    check(admin.status_code == 200 and admin.json().get("code") == 403, "Console accepted desktop login")
    return token


def check_temporary_logins(qa, account):
    # A standard client and a desktop without a supported credential store
    # retain their normal short-lived login when persistence is refused.
    linux = qa.request("/api/login", dict(
        account, type="account", id="lumapier-desktop:linux", uuid=str(uuid.uuid4()),
        deviceInfo={"type": "client", "os": "Linux", "name": "linux"},
    ))
    for token in (linux["access_token"], qa.signin(account)):
        request(qa, REMEMBER, token, {}, status=403)
        check(qa.request("/api/user/info", bearer=token)["name"] == account["username"],
              "Refused exchange disrupted a temporary login")
        qa.request("/api/logout", {}, bearer=token)


class Desktop:
    def __init__(self, qa, account, platform, name, installation=None, *, persist=False):
        self.qa = qa
        self.installation = installation or str(uuid.uuid4())
        self.name, self.platform = name, platform
        login = qa.request("/api/login", dict(
            account, type="account", id="lumapier-desktop:" + name, uuid=self.installation,
            deviceInfo={"type": "client", "os": platform, "name": name},
        ))
        check(login.get("access_token"), "Desktop login failed")
        self.token = remember(qa, login["access_token"]) if persist else login["access_token"]
        self.modern = False
        # The desktop uses this endpoint before restoring a saved login.
        restored = qa.request("/api/user/info", bearer=self.token)
        check(isinstance(restored.get("guid"), str) and restored["guid"] and
              restored["guid"] == login["user"]["guid"] and restored["name"] == account["username"],
              "Restored account does not match the original native login")
        result = request(qa, REGISTER, self.token, {})
        self.id = result["id"]
        check(result["code"] == 0 and re.fullmatch(r"[0-9]{10}", self.id), "Unexpected device ID")
        check(request(qa, REGISTER, self.token, {}) == result, "Unstable device registration")
        self.next_call = 0

    def directory(self):
        page = request(self.qa, DEVICES, self.token)
        rows = {row["id"]: row for row in page["data"]}
        check(page["code"] == 0 and page["local_id"] == self.id and len(rows) == len(page["data"]),
              "Duplicate desktop or incorrect local ID")
        return rows

    def socket(self):
        url = self.qa.url.replace("http", "ws", 1) + "/api/desktop/live"
        headers = {"Authorization": "Bearer " + self.token}
        if self.modern:
            headers["X-LumaPier-Desktop"] = "2"
        return connect(
            url, additional_headers=headers,
            proxy=None, compression=None, open_timeout=5, close_timeout=2,
        )

    def open(self, stack, *, modern=False):
        self.modern = modern
        self.ws = stack.enter_context(self.socket())
        self.expect("ready", id=self.id)

    def send(self, action, **values):
        self.ws.send(json.dumps(dict(type=action, **values)))

    def expect(self, action, **values):
        message = json.loads(self.ws.recv(timeout=8))
        check(all(message.get(k) == v for k, v in dict(type=action, **values).items()),
              f"Unexpected message while waiting for {action}")
        return message

    def barrier(self):
        # Ordered delivery makes a pong a deterministic check that the previous
        # command was processed. Any unexpected input or frame fails the test.
        self.send("ping")
        self.expect("pong")

    def call(self, host, *, watch=False, same=True, failure=None):
        time.sleep(max(0, self.next_call - time.monotonic()))
        self.send("call", id=host.id, watch=watch)
        self.next_call = time.monotonic() + 2.15
        if failure:
            self.expect("ended", reason=failure)
            return
        sid = self.expect("waiting")["sid"]
        check(str(uuid.UUID(sid)) == sid, "Expected a fresh session ID")
        host.expect("offer", sid=sid, id=self.id, name=self.name, same=same, watch=watch)
        return sid


def check_directory(qa, owner_id, household, visitor):
    first, second, mac = household
    check(len({d.id for d in [*household, visitor]}) == 4, "Device IDs were reused")
    for device in household:
        rows = device.directory()
        check(set(rows) == {d.id for d in household}, "Incorrect household scope")
        for other in household:
            row = rows[other.id]
            check(row["owner_guid"] == str(owner_id) and row["owned"] and row["status"] == 1
                  and row["row_id"] > 0 and row["online"] is False
                  and row["info"] == {"device_name": other.name, "os": other.platform}
                  and other.installation not in json.dumps(row), "Unexpected desktop metadata")
    check(set(visitor.directory()) == {visitor.id}, "Unexpected cross-account visibility")
    change = {"id": mac.id, "expected_version": 0, "alias": "书房"}
    request(qa, PREFERENCE, visitor.token, change, status=403)
    check(request(qa, PREFERENCE, first.token, change)["version"] == 1, "Alias write failed")
    request(qa, PREFERENCE, second.token, change, status=409)
    request(qa, PREFERENCE, second.token, {"id": mac.id, "expected_version": 1, "favorite": True})
    check(first.directory()[mac.id]["preference"] ==
          {"id": mac.id, "favorite": True, "alias": "书房", "version": 2}, "Preference mismatch")
    print("PASS  stable per-account installation IDs, same hostnames and synced preferences", flush=True)


def accept(viewer, host, sid, *, same=True):
    host.send("accept", sid=sid)
    for device in (viewer, host):
        msg = device.expect("started", sid=sid)
        if viewer.modern and host.modern:
            check(msg.get("v") == 2 and msg.get("same") is same, "Missing v2 capability or scope")
        else:
            check(set(msg) == {"type", "sid"}, "Unexpected extension in a legacy call")
    frame(viewer, host, sid)


def frame(viewer, host, sid):
    packet = sid.encode("ascii") + JPEG
    host.ws.send(packet)
    check(viewer.ws.recv(timeout=5) == packet, "Frame delivery failed")


def end(actor, other, sid, reason="closed"):
    actor.send("end", sid=sid)
    for device in (actor, other):
        device.expect("ended", sid=sid, reason=reason)


def check_stream(viewer, host, sid, *, same=True):
    # Misordered / unsupported settings must not change the other endpoint.
    host.send("profile", sid=sid, **PROFILE)
    viewer.send("profile", sid=sid, **dict(PROFILE, fps=0))
    viewer.send("echo", sid=sid, seq=1)
    host.send("probe", sid=sid, seq=1)
    host.barrier()
    viewer.barrier()
    host.barrier()
    viewer.send("profile", sid=sid, **PROFILE)
    host.expect("profile", sid=sid, **PROFILE)
    viewer.send("probe", sid=sid, seq=2)
    host.expect("probe", sid=sid, seq=2)
    host.send("echo", sid=sid, seq=2)
    viewer.expect("echo", sid=sid, seq=2)
    for sender, receiver in ((viewer, host), (host, viewer)):
        sender.send("lan", sid=sid, **CANDIDATE)
        if same:
            receiver.expect("lan", sid=sid, **CANDIDATE)
            sender.send("lan", sid=sid, **CANDIDATE)
        sender.barrier()
        receiver.barrier()
    viewer.send("relay", sid=sid)
    if same:
        host.expect("relay", sid=sid)
    viewer.send("relay", sid=sid)
    viewer.barrier()
    host.barrier()
    frame(viewer, host, sid)


def check_mixed_versions(modern, legacy):
    for viewer, host in ((modern, legacy), (legacy, modern)):
        sid = viewer.call(host)
        accept(viewer, host, sid)
        modern.send("lan", sid=sid, **CANDIDATE)
        modern.send("profile", sid=sid, **PROFILE)
        modern.barrier()
        legacy.barrier()
        viewer.send("input", sid=sid, event=MOVE)
        host.expect("input", sid=sid, event=MOVE)
        end(viewer, host, sid)
    print("PASS  mixed v1/v2 clients in both directions, no extension leakage", flush=True)


def check_legacy(viewer, host):
    with ExitStack() as stack:
        viewer.open(stack)
        host.open(stack)
        sid = viewer.call(host)
        accept(viewer, host, sid)
        end(host, viewer, sid)
    deadline = time.monotonic() + 3
    while any(row["online"] for row in viewer.directory().values()):
        check(time.monotonic() < deadline, "Closed legacy socket still online")
        time.sleep(.05)
    print("PASS  v1 session and reconnect before v2 negotiation", flush=True)


def check_links(qa, first, second, mac, visitor):
    with ExitStack() as stack:
        for device in (first, second, mac, visitor):
            device.open(stack, modern=device is not second)
        check(all(row["online"] for row in mac.directory().values()), "Online state not propagated")
        second.call(second, failure="unavailable")
        sid = first.call(mac)
        # Pairing cannot be accepted from the requesting end. The following
        # messages must not reach the other endpoint until the host accepts.
        first.send("accept", sid=sid)
        first.send("input", sid=sid, event=MOVE)
        first.send("lan", sid=sid, **CANDIDATE)
        first.send("profile", sid=sid, **PROFILE)
        first.barrier()
        mac.ws.send(sid.encode("ascii") + JPEG)
        mac.barrier()
        first.barrier()
        accept(first, mac, sid)
        try:
            with mac.socket():
                raise RuntimeError("Duplicate socket replaced an active host")
        except InvalidStatus as error:
            check(error.response.status_code == 409, "Expected duplicate connection conflict")
        mac.barrier()
        second.call(mac, failure="busy")
        check_stream(first, mac, sid)
        first.send("input", sid=sid, event=MOVE)
        mac.expect("input", sid=sid, event=MOVE)
        end(first, mac, sid)
        print("PASS  native account restore, online state, consent, self-call, duplicate and busy", flush=True)
        print("PASS  v2 settings, latency, LAN negotiation, relay fallback, JPEG and input", flush=True)
        check_mixed_versions(first, second)
        for device in (first, second, mac, visitor):
            device.barrier()

        rejected = visitor.call(second, same=False)
        end(second, visitor, rejected, "declined")
        watch = visitor.call(mac, same=False, watch=True)
        accept(visitor, mac, watch, same=False)
        check_stream(visitor, mac, watch, same=False)
        visitor.send("input", sid=watch, event=MOVE)
        visitor.barrier()
        mac.barrier()
        end(mac, visitor, watch)
        print("PASS  cross-account assistance, refusal and view-only mode", flush=True)

        for device in (first, second, mac, visitor):
            device.barrier()
        interrupted = mac.call(first)
        accept(mac, first, interrupted)
        mac.ws.close()
        first.expect("ended", sid=interrupted, reason="closed")
        check(not first.directory()[mac.id]["online"], "Disconnected viewer still online")
        mac.open(stack, modern=True)
        current = first.call(mac)
        check(current not in (sid, interrupted), "Session ID reused")
        accept(first, mac, current)
        first.send("input", sid=sid, event=MOVE)
        first.send("profile", sid=sid, **PROFILE)
        first.barrier()
        mac.barrier()
        session = current_session(qa, mac.token)["session_id"]
        path = f"/api/login-devices/{session}/revoke"
        request(qa, path, visitor.token, {}, status=404)
        request(qa, path, first.token, {})
        first.expect("ended", sid=current, reason="closed")
        request(qa, DEVICES, mac.token, status=401)
        expect_unauthorized(qa, mac.token)
        check(not first.directory()[mac.id]["online"], "Revoked desktop still online")
        second.ws.close()
        deadline = time.monotonic() + 3
        while first.directory()[second.id]["online"]:
            check(time.monotonic() < deadline, "Closed desktop still online")
            time.sleep(.05)
        print("PASS  session isolation, targeted revocation during control, disconnect and offline state", flush=True)


def verify(qa):
    # Exercise the same account layout as a personal deployment. Even the
    # initial administrator must only see their own desktops on these routes.
    check(qa.request("/health")["database"]["status"] == "ok", "Unhealthy database")
    check(qa.admin("setup/status")["can_initialize"], "Refusing to change an initialized server")
    stamp = secrets.token_hex(4)
    owner = {"username": "owner-" + stamp, "password": secrets.token_urlsafe(24)}
    info = qa.admin("setup/initialize", dict(owner, confirmPassword=owner["password"]))
    qa.token = info["token"]
    check(qa.admin("backups")["database"] == "postgresql", "Expected a fresh PostgreSQL instance")
    owner_id = qa.admin("user/current")["guid"]
    guest, guest_id = qa.account("visitor-" + stamp, 1)
    check_temporary_logins(qa, guest)
    initial = Desktop(qa, owner, "Windows", "office")
    first = Desktop(qa, owner, "Windows", "office", initial.installation, persist=True)
    check(first.id == initial.id, "Re-login changed the ID")
    second = Desktop(qa, owner, "Windows", "office")
    mac = Desktop(qa, owner, "macOS", "studio", persist=True)
    visitor = Desktop(qa, guest, "Windows", "office", first.installation, persist=True)
    print("PASS  Windows and macOS remembered logins, rotation, expiration and scope", flush=True)
    check_directory(qa, owner_id, [first, second, mac], visitor)
    check_legacy(mac, first)
    check_links(qa, first, second, mac, visitor)
    qa.request("/api/logout", {}, bearer=first.token)
    expect_unauthorized(qa, first.token)
    qa.admin("user/update", {"id": guest_id, "status": 2})
    expect_unauthorized(qa, visitor.token)
    request(qa, DEVICES, visitor.token, status=401)
    check(first.id in second.directory(), "Signing out unexpectedly removed the installation")
    print("PASS  sign-out and account disable invalidate saved desktop logins", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--empty-qa-port", type=int, required=True)
    args = parser.parse_args()
    if os.environ.get("LUMAPIER_DESKTOP_QA") != "isolated-postgresql":
        parser.error("Requires LUMAPIER_DESKTOP_QA=isolated-postgresql")
    qa = Console(args.empty_qa_port)
    try:
        verify(qa)
    finally:
        qa.http.close()


if __name__ == "__main__":
    main()
