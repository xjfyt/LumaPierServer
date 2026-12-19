"""Exercise an empty, disposable LumaPier on a forwarded loopback QA port."""

import argparse
import base64
from datetime import datetime, timedelta
import hashlib
import hmac
import json
from pathlib import Path
import secrets
import struct
import time
from urllib.parse import urlsplit
import uuid
from zoneinfo import ZoneInfo

import requests

if __package__:
    from .smoke_notifications import verify_notifications
    from .smoke_operations import verify_operations
    from .smoke_roles import verify_roles
else:
    from smoke_notifications import verify_notifications
    from smoke_operations import verify_operations
    from smoke_roles import verify_roles


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def code_for_test_account(secret):
    # The disposable test account enrolls through the same flow as the console.
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    digest = hmac.new(key, struct.pack(">Q", int(time.time()) // 30), hashlib.sha1).digest()
    index = digest[-1] & 15
    value = int.from_bytes(digest[index:index + 4], "big") & 0x7fffffff
    return f"{value % 1_000_000:06d}"


class Console:
    def __init__(self, port):
        check(22000 <= port <= 65535, "Use a dedicated, high-numbered QA port")
        self.url = f"http://127.0.0.1:{port}"
        self.http = requests.Session()
        self.http.trust_env = False
        self.token = ""
        self.initialized_here = False

    def request(self, path, body=None, *, method=None, bearer="", admin=False):
        headers = {"Accept-Language": "en"}
        if admin and self.token:
            headers["api-token"] = self.token
        if bearer:
            headers["Authorization"] = f"Bearer {bearer}"
        verb = method or ("GET" if body is None else "POST")
        response = self.http.request(verb, self.url + path, json=body, headers=headers,
                                     allow_redirects=False, timeout=20)
        check(200 <= response.status_code < 300, f"{verb} {path.split('?')[0]} HTTP {response.status_code}")
        if not response.content:
            return None
        if "json" not in response.headers.get("content-type", ""):
            return response.text
        return response.json()

    def admin(self, action, body=None, method=None):
        result = self.request("/api/admin/" + action, body, method=method, admin=True)
        check(result["code"] == 0, f"{action} returned business code {result['code']}")
        return result["data"]

    def setup(self, *, enroll=False):
        health = self.request("/health")
        check(health["status"] == health["database"]["status"] == "ok", "Unhealthy instance")
        check("LumaPier" in self.request("/_admin/"), "Missing built console")
        check(self.admin("setup/status")["can_initialize"], "Refusing to change an initialized server")
        password = secrets.token_urlsafe(24)
        login = {"username": "qa-" + secrets.token_hex(5), "password": password}
        info = self.admin("setup/initialize", dict(login, confirmPassword=password))
        self.token = info["token"]
        check(info["must_enroll_totp"] is False, "Unexpected mandatory authenticator on fresh setup")
        policy = self.admin("config/login-security")["login"]
        check(all(policy[key] is False for key in ("require_totp", "require_admin_totp", "new_user_require_totp")),
              "Fresh deployment should allow optional 2FA")
        print("PASS  fresh administrator opened settings without enrolling", flush=True)
        if enroll:
            enrollment = self.admin("user/myTfaSetup", {})
            secret = enrollment["secret"]
            step = int(time.time()) // 30
            self.admin("user/myTfaEnable", {"secret": secret, "code": code_for_test_account(secret)})
            self.token = ""
            # Wait for a genuinely new code after enrollment.
            while int(time.time()) // 30 <= step:
                time.sleep(0.5)
            challenge = self.admin("login", login)
            check(challenge.get("tfa_type") == "tfa_check", "Missing TOTP challenge")
            self.token = self.admin("login", {
                "type": "tfa_check", "secret": challenge["secret"], "tfaCode": code_for_test_account(secret)
            })["token"]
            print("PASS  optional enrollment requires a second factor on the next login", flush=True)
        backups = self.admin("backups")
        if backups["database"] == "postgresql":
            summary = backups["deployment_backup"]
            check(not backups["sqlite"] and not backups["running"], "Unexpected SQLite backup status")
            check(summary in ({"status": "unconfigured"}, {"status": "missing"}),
                  "Expected a new PostgreSQL database without a completed backup")
            print("PASS  PostgreSQL backup status on an empty deployment", flush=True)
            report = self.admin("diagnostics/run", {})
            if "capacity" in report:
                capacity = report["capacity"]
                check(capacity["database_bytes"] > 0, "Missing PostgreSQL database size")
                volumes = capacity["volumes"]
                check({v["kind"] for v in volumes} ==
                      {"api", "signal", "configuration", "recordings", "uploads", "runtime"},
                      "Missing mounted directory")
                for volume in volumes:
                    available = volume["available_bytes"]
                    expected = "low" if available < capacity["threshold_mib"] * 1024 ** 2 else "ok"
                    check(set(volume) == {"kind", "available_bytes", "total_bytes", "status"}
                          and 0 <= available <= volume["total_bytes"] and volume["status"] == expected,
                          "Invalid application capacity report")
                check(len(report["checks"]) == sum(report["summary"].values()), "Wrong diagnostics count")
                print("PASS  PostgreSQL database size and free space on six application mounts", flush=True)
        zone = ZoneInfo(self.admin("config/admin")["audit_timezone"])
        for action, days in [("overview", 7), ("overview?days=30", 30)]:
            before = datetime.now(zone).date()
            activity = self.admin(action)["activity"]
            after = datetime.now(zone).date()
            dates = [row["day"] for row in activity]
            check(any(dates == [(day - timedelta(days=i)).isoformat() for i in reversed(range(days))]
                      for day in (before, after)), f"{action} days do not match the audit timezone")
            check(any(row["logins"] > 0 for row in activity), "Administrator login missing from overview")
        self.initialized_here = True
        print("PASS  setup, administrator login and 7/30 days in the audit timezone", flush=True)

    def verify_inspections(self, row_id, member_token):
        member = Console(urlsplit(self.url).port)
        member.token = member_token
        check(member.request("/api/admin/overview?days=30", admin=True)["code"] == 401,
              "Member received the administrative overview")
        for action in ("overview?days=", "overview?days=31", "overview?days=7&days=30",
                       "peer/list?inspection=", "peer/list?inspection=unknown"):
            check(self.request("/api/admin/" + action, admin=True)["code"] == 101, f"{action} was accepted")

        # The only device has reported sysinfo but has never sent a heartbeat.
        totals = self.admin("overview?days=7")["totals"]
        check(totals["devices"] == totals["no_heartbeat_devices"] == totals["ungrouped_devices"] == 1
              and totals["online_devices"] == totals["offline_devices"] == totals["stale_devices"]
              == totals["disabled_devices"] == 0, "Unexpected inventory before the first heartbeat")
        for name in ("offline", "unreported", "stale", "disabled", "ungrouped"):
            key = "no_heartbeat_devices" if name == "unreported" else name + "_devices"
            listing = self.admin("peer/list?inspection=" + name)
            check(listing.get("inspection") == name and listing["total"] == totals[key],
                  f"{name} inspection disagrees with overview")
        path = f"peer/list?row_ids={row_id}&inspection=unreported"
        check(self.admin(path + "&online=false")["total"] == 1 and self.admin(path + "&online=true")["total"] == 0,
              "Watch list, inspection and online filters did not intersect")

    def find(self, category, field, value):
        rows = self.admin(category + "/list?page=1&page_size=100")["list"]
        found = [row for row in rows if row[field] == value]
        check(len(found) == 1, f"{category}: expected one matching item")
        return found[0]

    def account(self, name, group_id):
        login = {"username": name, "password": secrets.token_urlsafe(18)}
        self.admin("user/create", dict(login, nickname=name, group_id=group_id, status=1, is_admin=False))
        row = self.find("user", "username", name)
        return login, row["id"]

    def signin(self, login):
        result = self.request("/api/login", dict(login, type="account", id=str(100000000 + secrets.randbelow(800000000)),
                             uuid=str(uuid.uuid4()), deviceInfo={"os": "Windows", "name": "QA", "type": "desktop"}))
        check(result.get("access_token"), "Client login failed")
        return result["access_token"]

    def verify(self, scripts=None, *, qa_mail_sink=False, qa_notification_sink=False):
        check(self.initialized_here, "Refusing to run outside a newly initialized QA instance")
        configuration = self.admin("config/server")
        fields = {"id_server", "relay_server", "api_server", "ws_host", "ws_id_host", "ws_relay_host", "key"}
        managed = configuration["managed_fields"]
        prefix = "RUSTDESK_API_RUSTDESK_"
        check(isinstance(managed, dict) and set(managed) <= fields
              and all(isinstance(configuration[name], str) for name in fields)
              and all(source == prefix + name.upper() or (name == "key" and source == prefix + "KEY_FILE")
                      for name, source in managed.items()), "Unexpected deployment configuration metadata")
        check(self.admin("config/server", configuration, method="PATCH") == configuration,
              "An unchanged full configuration was not preserved")
        check(self.admin("config/server", {"ws_host": configuration["ws_host"]}, method="PATCH") == configuration,
              "A sparse edit reset other deployment fields")
        if managed:
            field = next(iter(managed))
            mixed = {name: "qa.invalid" for name in fields - set(managed)}
            mixed[field] = "" if configuration[field].strip() else "qa.invalid"
            rejected = self.request("/api/admin/config/server", mixed, admin=True, method="PATCH")
            check(rejected["code"] == 101 and managed[field] in rejected["message"]
                  and self.admin("config/server") == configuration, "Managed field changed or edit was not atomic")
        print(f"PASS  partial deployment configuration updates and {len(managed)} managed fields", flush=True)
        stamp = secrets.token_hex(3)
        team = "support-" + stamp
        devices = "stations-" + stamp
        self.admin("group/create", {"name": team})
        group_id = self.find("group", "name", team)["id"]
        self.admin("device_group/create", {"name": devices})
        device_group = self.find("device_group", "name", devices)["id"]
        owner, owner_id = self.account("owner-" + stamp, 1)
        member, _ = self.account("agent-" + stamp, group_id)
        owner_token = self.signin(owner)
        member_token = self.signin(member)
        device = {"id": str(100000000 + secrets.randbelow(800000000)), "uuid": str(uuid.uuid4())}
        version = "1.5.5"
        result = self.request("/api/sysinfo", dict(device, hostname="test-station", os="Windows",
                                                   username="test-user", version=version))
        check(result == "SYSINFO_UPDATED", "Stock device report not accepted")
        row_id = self.find("peer", "id", device["id"])["row_id"]
        self.verify_inspections(row_id, member_token)
        self.admin("peer/update", {"row_id": row_id, "user_id": owner_id, "group_id": device_group})
        groups = self.admin(f"device_group/list?name={devices}&include_presence=true")
        check(groups.get("as_of") and groups["total"] == 1 and groups["list"][0]["id"] == device_group,
              "Group name lookup and presence snapshot did not agree")
        counts = groups["list"][0]["presence"]
        check(counts["devices"] == counts["no_heartbeat_devices"] == 1
              and counts["online_devices"] == counts["offline_devices"] == counts["stale_devices"] == 0,
              "Unexpected group totals before the first heartbeat")
        check(self.admin(f"peer/list?group_id={device_group}&inspection=unreported")["total"] == 1,
              "Cannot drill into the selected group")
        check("presence" not in self.find("device_group", "name", devices),
              "Default device group lookup returned dashboard data")
        print("PASS  overview, device checks and optional per-group presence", flush=True)
        print("PASS  account, user group, device group, native login and inventory", flush=True)

        def allowed(token):
            return self.request("/api/server/authorize-connection", {"id": device["id"]}, bearer=token)["allowed"]

        grant = f"connection-grants/{group_id}/{device_group}"
        check(allowed(owner_token) and not allowed(member_token), "Unexpected initial grant")
        self.admin(grant, method="PUT")
        check(allowed(member_token), "Group membership did not take effect")
        visible = "/api/device-group/accessible?current=1&pageSize=100"
        peers = "/api/peers?accessible=&status=1&current=1&pageSize=100"
        check({"name": devices} in self.request(visible, bearer=member_token)["data"], "Missing granted group")
        device_list = self.request(peers, bearer=member_token)["data"]
        check(any(row["id"] == device["id"] for row in device_list), "Missing granted device")
        self.admin(grant, method="DELETE")
        check(not allowed(member_token), "Revocation did not take effect")
        check(not self.request(visible, bearer=member_token)["data"], "Revoked group still listed")
        check(not self.request(peers, bearer=member_token)["data"], "Revoked device still listed")
        print("PASS  connection decision before grant, after grant and after revocation", flush=True)

        guid = self.request("/api/ab/personal", bearer=member_token)["guid"]
        self.request(f"/api/ab/peer/add/{guid}", {"id": device["id"], "alias": "Test PC"}, bearer=member_token)
        book = self.request(f"/api/ab/peers?ab={guid}", bearer=member_token)
        check(any(row["id"] == device["id"] for row in book["data"]), "Address book entry missing")
        check(not allowed(member_token), "Address book unexpectedly granted access")
        print("PASS  personal address book round trip and authority separation", flush=True)

        def make_policy(name, options):
            data = {"name": name + stamp, "status": 1, "config_options": options}
            self.admin("strategy/create", data)
            data["id"] = self.find("strategy", "name", data["name"])["id"]
            return data

        def assign(policy_id, kind, target):
            self.admin("strategy/assign", {"strategy_id": policy_id, "target_type": kind, "target_id": target})

        def beat(revision=0, conns=None):
            body = dict(device, version=version, modified_at=revision)
            if conns:
                body["conns"] = conns
            return self.request("/api/heartbeat", body)

        group_policy = make_policy("base-", {"allow-remove-wallpaper": "Y"})
        custom = make_policy("specific-", {"enable-clipboard": "N"})
        assign(group_policy["id"], "device_group", device_group)
        assign(custom["id"], "peer", device["id"])
        policy_path = f"peer/effective-strategy/{row_id}"
        check(self.admin(policy_path)["source"] == "peer", "Wrong high-priority policy")
        first = beat()
        check(first.get("max_idle_seconds") == 45, "Missing idle heartbeat cap")
        watched = self.admin(f"peer/list?row_ids={row_id},{row_id}&online=true")
        check(watched.get("as_of", 0) > 0 and watched["total"] == 1
              and watched["list"][0]["row_id"] == row_id, "Unexpected watch list snapshot")
        totals = self.admin("overview")["totals"]
        check(totals["online_devices"] == 1 and totals["ungrouped_devices"] == totals["no_heartbeat_devices"] == 0,
              "Device assignment or heartbeat missing from overview")
        print("PASS  overview access, device inspections and first heartbeat", flush=True)
        check(first["strategy"]["config_options"]["enable-clipboard"] == "N", "Missing policy payload")
        rev = first["modified_at"]
        check(not beat(rev)["strategy"]["config_options"], "Unchanged policy repeated")
        self.admin("strategy/update", dict(custom, status=2))
        check(self.admin(policy_path) is None and beat(rev)["modified_at"] == 0, "Disabled policy inherited")
        assign(0, "peer", device["id"])
        check(self.admin(policy_path)["source"] == "device_group", "Removed policy did not restore inheritance")
        print("PASS  heartbeat delivery, acknowledgement, pause and inheritance", flush=True)

        connection_id = secrets.randbelow(1000000) + 1
        session_id = secrets.randbits(60)
        conn = dict(device, conn_id=connection_id)
        self.request("/api/audit/conn", dict(conn, action="new", session_id=0, ip="192.0.2.1"))
        self.request("/api/audit/conn", dict(conn, peer=["test", "operator"], session_id=session_id, type=0))
        beat(conns=[connection_id])
        active_path = f"active_connection/list?peer_id={device['id']}&exact_peer_id=true"
        initial = self.admin(active_path)["list"][0]
        beat(conns=[connection_id, connection_id])
        repeated = self.admin(active_path)
        check(repeated["total"] == 1 and repeated["list"][0]["id"] == initial["id"]
              and repeated["list"][0]["created_at"] == initial["created_at"],
              "Repeated heartbeat replaced the active connection")
        self.admin("peer/disconnect", {"row_id": row_id, "conn_ids": [connection_id]})
        check(beat(conns=[connection_id]).get("disconnect") == [connection_id], "Disconnect not delivered")
        self.request("/api/audit/conn", dict(conn, action="close", session_id=session_id))
        check(not beat().get("disconnect"), "Closed session still pending")
        check(self.admin(active_path)["total"] == 0, "Omitted conns did not clear the snapshot")
        print("PASS  watch scope, heartbeat cap and stable active connection identity", flush=True)
        self.request("/api/audit/file", dict(conn, peer_id="test", type=1, path="/tmp/fixture.txt", is_file=True,
                     info=json.dumps({"ip": "192.0.2.1", "name": "QA", "num": 1, "files": [["fixture.txt", 7]]})))
        self.request("/api/audit/alarm", dict(conn, typ=1, info="{}"))
        for kind in ["conn", "file", "alarm", "console"]:
            history = self.request(f"/api/audits/{kind}", bearer=self.token)
            check(history["total"] > 0, "Missing " + kind + " history")
        print("PASS  simulated session heartbeat, disconnect receipt and four audit feeds", flush=True)
        if scripts:
            verify_operations(self, scripts, stamp, group_policy["name"], qa_mail_sink=qa_mail_sink)
        verify_roles(self)
        if qa_notification_sink:
            verify_notifications(self)

        # A controller can reconnect with the same session after a host restart.
        # Keep the legacy row above and distinguish two new connection lifetimes.
        audit_path = f"audit_conn/list?peer_id={device['id']}&exact_peer_id=true"
        before = self.admin(audit_path)["total"]
        for label in ("first", "second"):
            instance = dict(conn, audit_instance=str(uuid.uuid4()))
            for fields in (dict(action="new", session_id=0),
                           dict(peer=[label, "operator"], session_id=session_id, type=0),
                           dict(action="close", session_id=session_id)):
                self.request("/api/audit/conn", dict(instance, nonce=str(uuid.uuid4()), **fields))
        after = self.admin(audit_path)
        latest = after["list"][:2]
        check(after["total"] == before + 2 and {item["from_peer"] for item in latest} == {"first", "second"}
              and all(item["close_time"] > 0 and "audit_instance" not in item for item in latest),
              "Same-number reconnects did not produce distinct closed sessions")
        print("PASS  independent audit records for reused connection and session numbers", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--empty-qa-port", type=int, required=True, help="Forwarded port on the empty QA instance")
    parser.add_argument("--rustdesk-res", type=Path, help="Trusted local checkout of RustDesk res/ to execute")
    parser.add_argument("--qa-mail-sink", action="store_true",
                        help="Requires isolated lumapier-qa-mail:1025. Enable the M06 invitation test")
    parser.add_argument("--qa-notification-sink", action="store_true",
                        help="Verify test notifications using the isolated lumapier-qa-notify:8080 receiver")
    args = parser.parse_args()
    if args.qa_mail_sink and not args.rustdesk_res:
        parser.error("--qa-mail-sink requires --rustdesk-res")
    qa = Console(args.empty_qa_port)
    qa.setup(enroll=True)
    qa.verify(args.rustdesk_res, qa_mail_sink=args.qa_mail_sink, qa_notification_sink=args.qa_notification_sink)
