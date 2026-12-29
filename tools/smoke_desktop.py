"""Exercise simulated desktops and mobile clients on disposable PostgreSQL.

Install the smoke_console.py dependencies plus websockets>=15. Forward the API
to a private loopback port, run once, then discard the test database.

LUMAPIER_DESKTOP_QA=isolated-postgresql python3 -B tools/smoke_desktop.py --empty-qa-port 35114

For HTTPS and WSS, forward through a local TLS proxy with a certificate for
127.0.0.1 and add --tls-ca /path/to/isolated-qa-ca.pem.

The loopback clients exchange synthetic frames and in-memory bytes only. App
and power events never invoke OS actions. No LAN candidate is contacted.
"""

import argparse
import base64
import hashlib
import json
import os
import re
import secrets
import ssl
import struct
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
MOBILE_PROFILE = {"height": 720, "quality": 70, "fps": 20, "auto": True}
DISPLAY_PROFILE = {"height": 1080, "quality": 80, "fps": 15, "auto": True}
MOBILE_FEATURES = ("mobile_control", "display", "mobile_lan")
FILE_BYTES = b"LumaPier" * 8192 + b"\n"
FILE_META = {"name": "示例.txt", "size": len(FILE_BYTES), "sha256": hashlib.sha256(FILE_BYTES).hexdigest()}
# Synthetic one-pixel PNG, no application or OS inventory is inspected.
ICON = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNIaFjwHwAFRAKA58vsNwAAAABJRU5ErkJggg=="
APPS = [
    {"id": f"{n:032x}", "name": f"示例应用 {n}", "icon": ICON if n % 2 else ""}
    for n in range(1, 49)
]
APP_ID = APPS[0]["id"]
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
    def __init__(self, qa, account, platform, name, installation=None, *, persist=False, mobile=False):
        self.qa = qa
        self.mobile = mobile
        self.features = ()
        self.installation = installation or str(uuid.uuid4())
        self.name, self.platform = name, platform
        prefix = "lumapier-viewer:" if mobile else "lumapier-desktop:"
        login = qa.request("/api/login", dict(
            account, type="account", id=prefix + name, uuid=self.installation,
            deviceInfo={"type": "client", "os": platform, "name": name},
        ))
        check(login.get("access_token"), "Desktop login failed")
        self.token = remember(qa, login["access_token"]) if persist else login["access_token"]
        self.modern = False
        self.catalog = False
        self.regions = False
        self.atlas = False
        self.avc = self.tailnet = self.feedback = False
        # The desktop uses this endpoint before restoring a saved login.
        restored = qa.request("/api/user/info", bearer=self.token)
        check(isinstance(restored.get("guid"), str) and restored["guid"] and
              restored["guid"] == login["user"]["guid"] and restored["name"] == account["username"],
              "Restored account does not match the original native login")
        result = request(qa, REGISTER, self.token, {})
        self.id = result["id"]
        check(result["code"] == 0 and re.fullmatch(r"[0-9]{10}", self.id), "Unexpected device ID")
        check(request(qa, REGISTER, self.token, {}) == result, "Unstable device registration")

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
        if self.catalog:
            headers["X-LumaPier-Catalog"] = "1"
        if self.regions:
            headers["X-LumaPier-Regions"] = "1"
        if self.tailnet:
            headers["X-LumaPier-Tailnet"] = "1"
        if self.feedback:
            headers["X-LumaPier-Feedback"] = "1"
        if self.avc:
            headers["X-LumaPier-AVC"] = "1"
            headers["X-LumaPier-AVC-Recovery"] = "1"
        if self.atlas:
            headers["X-LumaPier-Atlas"] = "1"
        for feature in self.features:
            headers["X-LumaPier-" + feature.replace("_", "-")] = "1"
        return connect(
            url, additional_headers=headers,
            ssl=ssl.create_default_context(cafile=self.qa.http.verify) if url.startswith("wss:") else None,
            proxy=None, compression=None, open_timeout=5, close_timeout=2,
        )

    def open(self, stack, *, modern=False, catalog=False, regions=False, atlas=False,
             tailnet=False, feedback=False, avc=False, features=()):
        self.modern = modern
        self.catalog = catalog
        self.regions = regions
        self.atlas = atlas
        self.tailnet = tailnet
        self.avc = avc
        self.feedback = feedback
        self.features = features
        self.ws = stack.enter_context(self.socket())
        self.next_call = self.next_catalog = 0
        ready = self.expect("ready", id=self.id)
        flags = dict.fromkeys(self.features, True)
        if self.mobile:
            if "android_host" not in flags:
                flags["viewer"] = True
            else:
                flags["android_authorizing"] = True
            check(ready == {"type": "ready", "id": self.id, **flags}, "Mobile role or features mismatch")
            return
        check(all(ready.get(key) is flags.get(key) for key in MOBILE_FEATURES), "Windows mobile features mismatch")
        check(ready.get("tools", False) is modern, "Desktop tool capability mismatch")
        check(ready.get("catalog", False) is (modern and catalog), "Catalog capability mismatch")

    def send(self, kind, **values):
        self.ws.send(json.dumps(dict(type=kind, **values)))

    def expect(self, kind, **values):
        message = json.loads(self.ws.recv(timeout=8))
        check(all(message.get(k) == v for k, v in dict(type=kind, **values).items()),
              f"Unexpected message while waiting for {kind}")
        return message

    def barrier(self):
        # Ordered delivery makes a pong a deterministic check that the previous
        # command was processed. Any unexpected input or frame fails the test.
        self.send("ping")
        self.expect("pong")

    def invite(self, kind, **values):
        time.sleep(max(0, self.next_call - time.monotonic()))
        self.send(kind, **values)
        self.next_call = time.monotonic() + 2.15

    def ask_catalog(self, host, *, denied=False):
        time.sleep(max(0, self.next_catalog - time.monotonic()))
        rid = uuid.uuid4().hex
        self.send("catalog_request", peer=host.id, rid=rid)
        self.next_catalog = time.monotonic() + 2.15
        if denied:
            self.expect("catalog_error", rid=rid)
            host.barrier()
            return
        host.expect("catalog_offer", peer=self.id, rid=rid)
        return rid

    def call(self, host, *, watch=False, same=True, failure=None, mobile_flags=None):
        fields = {"display": True} if mobile_flags and mobile_flags.get("display") else {}
        self.invite("call", id=host.id, watch=watch, **fields)
        if failure:
            self.expect("ended", reason=failure)
            return
        sid = self.expect("waiting")["sid"]
        check(str(uuid.UUID(sid)) == sid, "Expected a fresh session ID")
        expected = dict(sid=sid, id=self.id, name=self.name, same=same, watch=watch)
        offer = host.expect("offer", **expected)
        if self.mobile or host.mobile:
            check(offer == {"type": "offer", **expected, **(mobile_flags or {})}, "Incorrect mobile offer")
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
            check(msg.get("regions") is (True if viewer.regions and host.regions else None),
                  "Region negotiation mismatch")
            atlas = viewer.regions and host.regions and viewer.atlas and host.atlas
            check(msg.get("avc") is (True if viewer.avc and host.avc else None),
                  "AVC negotiation mismatch")
            check(msg.get("avc_recovery") is (True if viewer.avc and host.avc else None),
                  "AVC recovery negotiation mismatch")
            check(msg.get("atlas") is (True if atlas else None), "Atlas negotiation mismatch")
            check(msg.get("tailnet") is (True if same and viewer.tailnet and host.tailnet else None),
                  "Tailnet negotiation mismatch")
            check(msg.get("feedback") is (True if viewer.feedback and host.feedback else None),
                  "Receive feedback negotiation mismatch")
            check(msg.get("v") == 2 and msg.get("same") is same, "Missing v2 capability or scope")
            if viewer.mobile:
                # Only Windows understands the role marker in a mixed-version watch.
                expected = {"type": "started", "sid": sid, "v": 2, "same": same}
                if device is host and "mobile_control" in host.features:
                    expected["mobile"] = True
                check(msg == expected, "Unexpected mobile extensions in legacy watch")
        else:
            check(set(msg) == {"type", "sid"}, "Unexpected extension in a legacy call")
    if viewer.mobile:
        # The server directs Windows to use the relay before the first frame.
        host.expect("relay", sid=sid)
        viewer.send("profile", sid=sid, **MOBILE_PROFILE)
        host.expect("profile", sid=sid, **MOBILE_PROFILE)
    frame(viewer, host, sid)


def frame(viewer, host, sid):
    packet = sid.encode("ascii") + JPEG
    host.ws.send(packet)
    check(viewer.ws.recv(timeout=5) == packet, "Frame delivery failed")


def end(actor, other, sid, reason="closed"):
    actor.send("end", sid=sid)
    for device in (actor, other):
        device.expect("ended", sid=sid, reason=reason)


def check_avc(viewer, host, sid):
    # Exercise the envelope only. These mock access units are not decoded.
    def packet(seq):
        return (sid.encode("ascii") + b"LPH1"
                + struct.pack(">IB4H", seq, int(seq == 1), 1920, 1080, 1920, 1080)
                + b"\x00\x00\x00\x01" + (b"\x65" if seq == 1 else b"\x41"))

    host.send("avc_refresh", sid=sid)
    host.send("avc_stop", sid=sid)
    viewer.ws.send(packet(1))
    host.barrier()
    viewer.barrier()
    for seq in [1, 2, 3]:
        host.ws.send(packet(seq))
    for seq in [1, 2, 3]:
        check(viewer.ws.recv(timeout=5) == packet(seq), "AVC burst arrived out of order")
    viewer.send("avc_refresh", sid=sid)
    host.expect("avc_refresh", sid=sid)
    host.ws.send(packet(1))
    check(viewer.ws.recv(timeout=5) == packet(1), "AVC independent frame lost after refresh")
    viewer.send("avc_stop", sid=sid)
    host.expect("avc_stop", sid=sid)
    viewer.send("avc_stop", sid=sid)
    viewer.send("avc_refresh", sid=sid)
    viewer.barrier()
    host.ws.send(packet(4))
    host.barrier()
    viewer.barrier()
    frame(viewer, host, sid)
    print("PASS  AVC relay order, viewer-only refresh and stop, delayed frame rejection and JPEG recovery", flush=True)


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
    viewer.send("profile", sid=sid, mbps=0, **PROFILE)
    auto = host.expect("profile", sid=sid, **PROFILE)
    check("mbps" not in auto, "Default bitrate changed the original settings message")
    viewer.send("profile", sid=sid, mbps=101, **PROFILE)
    viewer.send("profile", sid=sid, mbps=6, **PROFILE)
    if viewer.atlas and host.atlas and viewer.regions and host.regions:
        host.expect("profile", sid=sid, mbps=6, **PROFILE)
    viewer.barrier()
    host.barrier()
    viewer.send("probe", sid=sid, seq=2)
    host.expect("probe", sid=sid, seq=2)
    host.send("echo", sid=sid, seq=2)
    viewer.expect("echo", sid=sid, seq=2)
    report = dict(kbps=3810, received=30, decoded=28, decode_ms=9)
    host.send("feedback", sid=sid, **report)
    viewer.send("feedback", sid=sid, **dict(report, received=241))
    viewer.send("feedback", sid=sid, **report)
    if viewer.feedback and host.feedback:
        host.expect("feedback", sid=sid, **report)
    viewer.barrier()
    host.barrier()
    mixed = dict(CANDIDATE, addrs=CANDIDATE["addrs"] + ["100.110.111.112:55000"])
    for sender, receiver in ((viewer, host), (host, viewer)):
        sender.send("lan", sid=sid, **dict(CANDIDATE, addrs=["100.100.100.100:5000"]))
        sender.send("lan", sid=sid, **mixed)
        if same:
            if viewer.tailnet and host.tailnet:
                receiver.expect("lan", sid=sid, **mixed)
            else:
                sender.send("lan", sid=sid, **CANDIDATE)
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


def check_regions(viewer, host, sid):
    key = sid.encode("ascii")
    metadata = b"LPK1" + struct.pack(">HHI", 2, 2, 7)
    # Place application data after the JFIF marker of the synthetic JPEG.
    full = key + JPEG[:20] + struct.pack(">HH", 0xffef, len(metadata) + 2) + metadata + JPEG[20:]
    patch = key + b"LPR1" + struct.pack(">IHHHH", 7, 0, 0, 2, 2) + JPEG
    atlas = (key + b"LPA1" + struct.pack(">IHHB", 7, 2, 2, 2)
             + struct.pack(">6H", 0, 0, 1, 2, 0, 0)
             + struct.pack(">6H", 1, 0, 1, 2, 1, 0) + JPEG)
    # Copy row 1 to row 0 in the acknowledged image, then replace row 1.
    scroll = (key + b"LPS1" + struct.pack(">I6H", 7, 0, 0, 2, 1, 0, 1)
              + struct.pack(">HHB", 2, 2, 1)
              + struct.pack(">6H", 0, 1, 2, 1, 0, 0) + JPEG)
    host.ws.send(full)
    check(viewer.ws.recv(timeout=5) == full, "Full image marker was lost")
    host.ws.send(patch)
    host.ws.send(atlas)
    host.ws.send(scroll)
    host.send("frame_ack", sid=sid, base=7)
    host.barrier()
    viewer.barrier()
    viewer.send("frame_ack", sid=sid, base=7)
    host.expect("frame_ack", sid=sid, base=7)
    host.ws.send(patch)
    check(viewer.ws.recv(timeout=5) == patch, "Acknowledged region not received")
    host.ws.send(atlas)
    check(viewer.ws.recv(timeout=5) == atlas, "Acknowledged atlas not received")
    host.ws.send(scroll)
    check(viewer.ws.recv(timeout=5) == scroll, "Acknowledged scroll update not received")
    viewer.send("frame_ack", sid=sid, base=8)
    host.expect("frame_ack", sid=sid, base=8)
    host.ws.send(scroll)
    host.ws.send(atlas)
    host.ws.send(patch)
    host.barrier()
    viewer.barrier()
    print("PASS  region negotiation, WSS frame ACK direction and stale region rejection", flush=True)
    print("PASS  atlas negotiation, manual bitrate, acknowledged atlas and stale atlas rejection", flush=True)
    print("PASS  acknowledged vertical scroll with one tile, stale scroll rejection", flush=True)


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
    wait_offline(viewer)
    print("PASS  v1 session and reconnect before v2 negotiation", flush=True)


def wait_offline(*accounts):
    deadline = time.monotonic() + 3
    while any(row["online"] for account in accounts for row in account.directory().values()):
        check(time.monotonic() < deadline, "Closed desktop socket still online")
        time.sleep(.05)


def check_watch_counts(qa, active, slots, *, controls=0):
    live = qa.admin("overview")["desktop_live"]
    check(live["active_sessions"] == active and live["watch_sessions"] == active - controls
          and live["used_slots"] == slots, "Dashboard session counts or occupied slots out of sync")


def check_mobile_session(viewer, host, mode, *, decline=False):
    phone, windows = (viewer, host) if viewer.mobile else (host, viewer)
    lan = "mobile_lan" in viewer.features and "mobile_lan" in host.features
    flags = {"mobile": True}
    if mode == "display":
        flags["display"] = True
    if lan:
        flags["mobile_lan"] = True
    control = mode == "control"
    sid = viewer.call(host, watch=not control, mobile_flags=flags)
    if decline:
        end(host, viewer, sid, "declined")
        check_watch_counts(viewer.qa, 0, 0)
        return
    if host.mobile and control:
        # The OS permission dialog gets its own window, but only accept grants access.
        host.send("authorizing", sid=sid)
        host.expect("authorizing", sid=sid)
        host.send("authorizing", sid=sid)
        host.barrier()
        check_watch_counts(viewer.qa, 0, 1)
    host.send("accept", sid=sid)
    if control:
        flags["control"] = True
    for device in (viewer, host):
        started = device.expect("started", sid=sid)
        check(started == {"type": "started", "sid": sid, "same": True, "v": 2, **flags},
              "Incorrect mobile mode or transport negotiation")
    check_watch_counts(viewer.qa, 1, 1, controls=int(control))

    if lan:
        # Signal only. No client resolves or connects to the synthetic endpoint.
        viewer.send("profile", sid=sid, **MOBILE_PROFILE)
        host.expect("profile", sid=sid, **MOBILE_PROFILE)
        candidate = dict(CANDIDATE, nonce=base64.b64encode(secrets.token_bytes(32)).decode("ascii"))
        windows.send("mobile_lan", sid=sid, **candidate)
        phone.expect("mobile_lan", sid=sid, **candidate)
        if viewer.mobile:
            # An accepted Windows host may relay a preview before LAN confirmation.
            frame(viewer, host, sid)
        phone.send("mobile_connected", sid=sid)
        windows.expect("mobile_connected", sid=sid)
        if mode == "display":
            viewer.send("profile", sid=sid, mbps=0, **DISPLAY_PROFILE)
            host.expect("profile", sid=sid, **DISPLAY_PROFILE)
        if control and viewer.mobile:
            # Committed text stays on WSS while frames and pointer events use LAN.
            viewer.send("text", sid=sid, text="直连")
            host.expect("text", sid=sid, text="直连")
        viewer.send("relay", sid=sid)
        host.expect("relay", sid=sid)
    else:
        windows.expect("relay", sid=sid)
    viewer.send("profile", sid=sid, **MOBILE_PROFILE)
    host.expect("profile", sid=sid, **MOBILE_PROFILE)
    frame(viewer, host, sid)
    if control:
        for event in (MOVE, {"kind": "release"}):
            viewer.send("input", sid=sid, event=event)
            host.expect("input", sid=sid, event=event)
        if viewer.mobile:
            viewer.send("text", sid=sid, text="你好")
            host.expect("text", sid=sid, text="你好")
    end(viewer, host, sid)
    check_watch_counts(viewer.qa, 0, 0)


def check_mobile_links(android, ios, windows, other):
    with ExitStack() as stack:
        windows.open(stack, modern=True, features=MOBILE_FEATURES)
        android.open(stack, modern=True, features=MOBILE_FEATURES)
        ios.open(stack, modern=True, features=("mobile_control", "display"))
        directory = android.directory()
        check(directory[windows.id]["capabilities"] == {
            "watch": True, "mobile_control": True, "display": True, "busy": False,
        }, "Missing online Windows capabilities")
        check("capabilities" not in directory[other.id] and
              "capabilities" not in windows.directory()[windows.id], "Unexpected capabilities")
        check_mobile_session(android, windows, "control", decline=True)
        check_mobile_session(ios, windows, "display", decline=True)
        check_mobile_session(ios, windows, "display")
        check_mobile_session(android, windows, "control")
        check_mobile_session(ios, windows, "watch")
        check_mobile_session(android, windows, "display")
        # An upgraded phone can still watch a Windows peer that only knows v2.
        other.open(stack, modern=True)
        sid = android.call(other, watch=True)
        check(ios.directory()[other.id]["capabilities"] == {
            "watch": True, "mobile_control": False, "display": False, "busy": True,
        }, "Incorrect pending watch-only capabilities")
        accept(android, other, sid)
        end(android, other, sid)
        check(not ios.directory()[other.id]["capabilities"]["busy"], "Stale busy state")
    wait_offline(windows)
    print("PASS  Windows consent and decline, Android input and text, iOS display and watch, legacy v2", flush=True)
    print("PASS  Android second display 1080p LAN profile and 720p relay fallback", flush=True)

    # Android explicitly switches to a foreground host connection on the same installation.
    with ExitStack() as stack:
        android.open(stack, modern=True, features=("android_host", "mobile_lan"))
        ios.open(stack, modern=True)
        windows.open(stack, modern=True, features=MOBILE_FEATURES)
        other.open(stack, modern=True, features=("mobile_control",))
        check(android.id not in windows.directory(), "Android host listed as a desktop target")
        check_mobile_session(windows, android, "control", decline=True)
        check_mobile_session(other, android, "watch")
        # A legacy viewer gets its original response, even with upgraded Windows.
        sid = ios.call(windows, watch=True, mobile_flags={"mobile": True})
        accept(ios, windows, sid)
        end(ios, windows, sid)
        check_mobile_session(windows, android, "control")
    wait_offline(windows)
    print("PASS  Android consent and decline, Windows watch and control, two-way LAN signaling and fallback", flush=True)


def check_mobile_viewers(qa, owner, windows, legacy, mac):
    android = Desktop(qa, owner, "Android", "Android", mobile=True)
    ios = Desktop(qa, owner, "iOS", "iOS", mobile=True)
    sessions = request(qa, "/api/login-devices", windows.token)["data"]
    for mobile in (android, ios):
        request(qa, REMEMBER, mobile.token, {}, status=403)
        request(qa, PREFERENCE, mobile.token, {"id": windows.id, "expected_version": 0,
                                               "favorite": True}, status=403)
        check(set(mobile.directory()) == {windows.id, legacy.id},
              "Viewer should see only Windows installations of its own account")
        check(sum(row["platform"] == mobile.platform and row["name"] == mobile.name
                  and not row["current"] for row in sessions) == 1, "Missing mobile sign-in")
    check(set(windows.directory()) == {windows.id, legacy.id, mac.id},
          "Mobile viewer unexpectedly listed as a desktop target")
    print("PASS  Android and iOS temporary sign-ins and read-only Windows directory", flush=True)
    check_mobile_links(android, ios, windows, legacy)

    # Previous clients only declare v2, without any mobile control or display headers.
    with ExitStack() as stack:
        windows.open(stack, modern=True, catalog=True, regions=True, atlas=True,
                     tailnet=True, feedback=True, avc=True)
        legacy.open(stack)
        android.open(stack, modern=True)
        ios.open(stack, modern=True)
        check(all(row["online"] for row in android.directory().values()), "Windows desktops not online")
        check(ios.directory()[legacy.id]["capabilities"] == {
            "watch": False, "mobile_control": False, "display": False, "busy": False,
        }, "Legacy v1 desktop advertised mobile support")
        check_watch_counts(qa, 0, 0)
        ios.call(legacy, watch=True, failure="unavailable")
        legacy.barrier()
        cancelled = android.call(windows, watch=True)
        check_watch_counts(qa, 0, 1)
        end(android, windows, cancelled)
        check_watch_counts(qa, 0, 0)

        watching = android.call(windows, watch=True)
        accept(android, windows, watching)
        check_watch_counts(qa, 1, 1)
        android.barrier()
        windows.barrier()
        end(android, windows, watching)
        check_watch_counts(qa, 0, 0)
        print("PASS  Android watch, cancellation, Windows relay, JPEG, 720p profile and dashboard counts", flush=True)

        interrupted = ios.call(windows, watch=True)
        accept(ios, windows, interrupted)
        ios.ws.close()
        windows.expect("ended", sid=interrupted, reason="closed")
        check_watch_counts(qa, 0, 0)
        qa.request("/api/logout", {}, bearer=ios.token)
        expect_unauthorized(qa, ios.token)

        resumed = android.call(windows, watch=True)
        accept(android, windows, resumed)
        session = next(row["session_id"] for row in sessions if row["platform"] == "Android")
        request(qa, f"/api/login-devices/{session}/revoke", windows.token, {})
        windows.expect("ended", sid=resumed, reason="closed")
        request(qa, DEVICES, android.token, status=401)
        check_watch_counts(qa, 0, 0)
    wait_offline(windows)
    print("PASS  v1 refusal, iOS disconnect and logout, Windows revocation during Android watch", flush=True)


def check_catalog(first, second, mac, visitor):
    with ExitStack() as stack:
        for device in (first, second, mac, visitor):
            device.open(stack, modern=True, catalog=True)
        # A full catalog is larger than a normal signaling envelope. It may
        # contain Unicode labels and icons, never local executable paths.
        rid = first.ask_catalog(mac)
        mac.send("catalog_result", rid=rid, apps=APPS)
        first.expect("catalog_result", rid=rid, apps=APPS)
        sid = first.call(mac)
        accept(first, mac, sid)
        first.send("app", sid=sid, app=APP_ID)
        mac.expect("app", sid=sid, app=APP_ID)
        mac.send("app_result", sid=sid, app=APP_ID, ok=False)
        first.expect("app_result", sid=sid, app=APP_ID, ok=False)
        second.ask_catalog(mac, denied=True)
        end(first, mac, sid)
        visitor.ask_catalog(mac, denied=True)

        declined = mac.ask_catalog(second)
        second.send("catalog_error", rid=declined)
        for device in (mac, second):
            device.expect("catalog_error", rid=declined)
        cancelled = first.ask_catalog(second)
        first.send("catalog_cancel", rid=cancelled)
        for device in (first, second):
            device.expect("catalog_error", rid=cancelled)
        interrupted = second.ask_catalog(first)
        first.ws.close()
        second.expect("catalog_error", rid=interrupted)
        duplicate = mac.ask_catalog(second)
        second.send("catalog_result", rid=duplicate, apps=[APPS[0], APPS[0]])
        for device in (mac, second):
            device.expect("catalog_error", rid=duplicate)

        # The old v2 client retains desktop control without catalog support.
        first.open(stack, modern=True)
        mac.ask_catalog(first, denied=True)
        sid = mac.call(first)
        accept(mac, first, sid)
        mac.send("app", sid=sid, app=APP_ID)
        mac.barrier()
        first.barrier()
        end(mac, first, sid)
    wait_offline(first, visitor)
    print("PASS  48-app catalog, consent, cancellation, disconnect, busy, account and version scope", flush=True)


def tool_offer(sender, receiver, tool, *, failure=None, **metadata):
    command = "file_offer" if tool == "file" else "power_request"
    sender.invite(command, id=receiver.id, **metadata)
    if failure:
        check("sid" not in sender.expect(tool + "_ended", reason=failure), "Rejected offer allocated a session")
        receiver.barrier()
        return
    sid = sender.expect(tool + "_waiting")["sid"]
    check(str(uuid.UUID(sid)) == sid, "Expected a tool session ID")
    receiver.expect(tool + "_offer", sid=sid, id=sender.id, peer=sender.name, **metadata)
    return sid


def start_transfer(sender, receiver):
    sid = tool_offer(sender, receiver, "file", **FILE_META)
    receiver.send("file_accept", sid=sid)
    for device in (sender, receiver):
        device.expect("file_started", sid=sid)
    return sid


def check_tools(stack, first, legacy, mac, visitor):
    tool_offer(first, legacy, "file", failure="unavailable", **FILE_META)
    tool_offer(visitor, mac, "file", failure="unavailable", **FILE_META)
    refused = tool_offer(mac, first, "file", **FILE_META)
    mac.send("file_accept", sid=refused)
    mac.ws.send(b"LPF1" + refused.encode("ascii") + bytes(8) + FILE_BYTES[:1])
    mac.barrier()
    first.barrier()
    first.send("file_end", sid=refused)
    for device in (first, mac):
        device.expect("file_ended", sid=refused, reason="declined")

    sid = start_transfer(first, mac)
    received = bytearray()
    for offset in range(0, len(FILE_BYTES), 65536):
        chunk = FILE_BYTES[offset:offset + 65536]
        packet = b"LPF1" + sid.encode("ascii") + offset.to_bytes(8, "big") + chunk
        first.ws.send(packet)
        delivered = mac.ws.recv(timeout=5)
        check(delivered == packet, "File chunk or offset changed")
        received.extend(delivered[48:])
        mac.send("file_ack", sid=sid, offset=len(received))
        first.expect("file_ack", sid=sid, offset=len(received))
    check(hashlib.sha256(received).hexdigest() == FILE_META["sha256"], "Received file digest mismatch")
    for device in (first, mac):
        device.expect("file_ended", sid=sid, reason="completed")

    interrupted = start_transfer(mac, first)
    first.ws.close()
    mac.expect("file_ended", sid=interrupted, reason="closed")
    first.open(stack, modern=True, catalog=True)
    print("PASS  in-memory transfer, chunk acknowledgements, decline, disconnect and scope", flush=True)

    # These clients only exchange typed events. No OS actions run in QA.
    tool_offer(visitor, mac, "power", failure="unavailable", action="restart")
    shutdown = tool_offer(first, mac, "power", action="shutdown")
    first.send("power_result", sid=shutdown, ok=True)
    first.barrier()
    mac.barrier()
    mac.send("power_end", sid=shutdown)
    for device in (first, mac):
        device.expect("power_ended", sid=shutdown, reason="declined")
    restart = tool_offer(mac, first, "power", action="restart")
    first.send("power_result", sid=restart, ok=True)
    for device in (first, mac):
        device.expect("power_ended", sid=restart, reason="completed")
    print("PASS  simulated power confirmation, decline and account scope", flush=True)


def check_app_scope(first, mac, visitor):
    # Keep the account and the viewing mode as independent checks.
    for viewer, same, watch in ((first, True, True), (visitor, False, False)):
        sid = viewer.call(mac, same=same, watch=watch)
        accept(viewer, mac, sid, same=same)
        viewer.send("app", sid=sid, app=APP_ID)
        viewer.barrier()
        mac.barrier()
        mac.send("app_result", sid=sid, app=APP_ID, ok=True)
        mac.barrier()
        viewer.barrier()
        end(viewer, mac, sid)
    print("PASS  simulated app events restricted to confirmed same-account control", flush=True)


def check_links(qa, first, second, mac, visitor):
    with ExitStack() as stack:
        for device in (first, second, mac, visitor):
            device.open(stack, modern=device is not second, catalog=device is not second,
                        regions=device is not second, atlas=device in (first, mac),
                        tailnet=device is not second, feedback=device is not second,
                        avc=device is not second)
        check(all(row["online"] for row in mac.directory().values()), "Online state not propagated")
        second.call(second, failure="unavailable")
        sid = first.call(mac)
        # Pairing cannot be accepted from the requesting end. The following
        # messages must not reach the other endpoint until the host accepts.
        first.send("accept", sid=sid)
        first.send("input", sid=sid, event=MOVE)
        first.send("app", sid=sid, app=APP_ID)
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
        print("PASS  mixed LAN and tailnet signalling, reserved IP rejection and viewer feedback", flush=True)
        check_avc(first, mac, sid)
        check_regions(first, mac, sid)
        tool_offer(first, mac, "file", failure="busy", **FILE_META)
        tool_offer(mac, first, "power", failure="busy", action="restart")
        first.send("app", sid=sid, app=APP_ID)
        mac.expect("app", sid=sid, app=APP_ID)
        mac.send("app_result", sid=sid, app=APPS[1]["id"], ok=True)
        mac.send("app_result", sid=sid, app=APP_ID, ok=True)
        first.expect("app_result", sid=sid, app=APP_ID, ok=True)
        # A single application can be requested once per control session.
        first.send("app", sid=sid, app=APPS[1]["id"])
        mac.send("app_result", sid=sid, app=APP_ID, ok=True)
        first.barrier()
        mac.barrier()
        first.send("input", sid=sid, event=MOVE)
        mac.expect("input", sid=sid, event=MOVE)
        end(first, mac, sid)
        print("PASS  native account restore, online state, consent, self-call, duplicate and busy", flush=True)
        print("PASS  v2 settings, latency, LAN negotiation, relay fallback, JPEG and input", flush=True)
        check_mixed_versions(first, second)
        for device in (first, second, mac, visitor):
            device.barrier()
        check_tools(stack, first, second, mac, visitor)
        check_app_scope(first, mac, visitor)
        for device in (first, second, mac, visitor):
            device.barrier()

        rejected = visitor.call(second, same=False)
        end(second, visitor, rejected, "declined")
        watch = visitor.call(mac, same=False, watch=True)
        accept(visitor, mac, watch, same=False)
        check_stream(visitor, mac, watch, same=False)
        check_avc(visitor, mac, watch)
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
        mac.open(stack, modern=True, catalog=True)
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
    check_mobile_viewers(qa, owner, first, second, mac)
    check_legacy(mac, first)
    check_catalog(first, second, mac, visitor)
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
    parser.add_argument("--tls-ca", help="Verify the loopback HTTPS/WSS proxy with this QA CA file")
    args = parser.parse_args()
    if os.environ.get("LUMAPIER_DESKTOP_QA") != "isolated-postgresql":
        parser.error("Requires LUMAPIER_DESKTOP_QA=isolated-postgresql")
    qa = Console(args.empty_qa_port)
    if args.tls_ca:
        qa.url = qa.url.replace("http:", "https:", 1)
        qa.http.verify = args.tls_ca
    try:
        verify(qa)
    finally:
        qa.http.close()


if __name__ == "__main__":
    main()
