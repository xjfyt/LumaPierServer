"""Run trusted, local RustDesk res/ entrypoints against a fresh loopback QA instance."""

import contextlib
import csv
import io
import json
import re
import runpy
import secrets
import sys
from unittest.mock import patch
from urllib.parse import urlsplit
import uuid

import requests


# Numbering follows the M01–M65 RustDesk script compatibility matrix.
OPERATIONS = {
    1: "GET /api/users",
    2: "POST /api/users/{guid}/disable",
    3: "POST /api/users/{guid}/enable",
    4: "DELETE /api/users/{guid}",
    5: "POST /api/users",
    6: "POST /api/users/invite",
    7: "PUT /api/users/tfa/totp/enforce",
    8: "PUT /api/users/disable_login_verification",
    9: "POST /api/users/force-logout",
    10: "GET /api/user-groups",
    11: "POST /api/user-groups",
    12: "PATCH /api/user-groups/{guid}",
    13: "DELETE /api/user-groups/{guid}",
    14: "POST /api/user-groups/{guid}",
    15: "GET /api/device-groups",
    16: "POST /api/device-groups",
    17: "PATCH /api/device-groups/{guid}",
    18: "DELETE /api/device-groups/{guid}",
    19: "POST /api/device-groups/{guid}",
    20: "DELETE /api/device-groups/{guid}/devices",
    21: "GET /api/devices",
    22: "POST /api/devices/{guid}/disable",
    23: "POST /api/devices/{guid}/enable",
    24: "DELETE /api/devices/{guid}",
    25: "POST /api/devices/{guid}/assign",
    26: "GET /api/ab/personal",
    27: "GET /api/ab/shared/profiles",
    28: "GET /api/ab/peers",
    29: "GET /api/ab/tags/{guid}",
    30: "POST /api/ab/peer/add/{guid}",
    31: "DELETE /api/ab/peer/{guid}",
    32: "PUT /api/ab/peer/update/{guid}",
    33: "POST /api/ab/tag/add/{guid}",
    34: "PUT /api/ab/tag/update/{guid}",
    35: "DELETE /api/ab/tag/{guid}",
    36: "POST /api/ab/shared/add",
    37: "PUT /api/ab/shared/update/profile",
    38: "DELETE /api/ab/shared",
    39: "GET /api/ab/rules",
    40: "POST /api/ab/rule",
    41: "PATCH /api/ab/rule",
    42: "DELETE /api/ab/rules",
    43: "GET /api/strategies",
    44: "GET /api/strategies/{guid}",
    45: "PUT /api/strategies/{guid}/status",
    46: "POST /api/strategies/assign",
    47: "GET /api/audits/conn",
    48: "GET /api/audits/file",
    49: "GET /api/audits/console",
    50: "GET /api/audits/alarm",
    51: "GET /api/admin-roles",
    52: "GET /api/admin-roles/{guid}",
    53: "POST /api/admin-roles",
    54: "PUT /api/admin-roles/{guid}",
    55: "DELETE /api/admin-roles",
    56: "POST /api/admin-roles/{guid}/users",
    57: "DELETE /api/admin-roles/{guid}/users",
    58: "GET /api/control-roles",
    59: "GET /api/control-roles/{guid}",
    60: "POST /api/control-roles",
    61: "PUT /api/control-roles/{guid}",
    62: "DELETE /api/control-roles",
    63: "PUT /api/control-roles/enable",
    64: "DELETE /api/control-roles/users",
    65: "POST /api/control-roles/{guid}/users",
}


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


class OfficialScripts:
    def __init__(self, qa, scripts):
        self.qa = qa
        self.scripts = scripts
        self.passed = set()

    def __call__(self, number, name, command, *args):
        """Observe successful HTTP requests, not just the scripts' exit codes."""
        label = f"M{number:02} {name}.py {command}"
        expected = OPERATIONS[number].replace("{guid}", "[^/?]+")
        responses = []
        original = requests.Session.request
        last_status = None

        def send(session, method, url, **kwargs):
            nonlocal last_status
            check(url.startswith(self.qa.url + "/api/"), "Only the local QA API is allowed")
            match = re.fullmatch(expected, f"{method.upper()} {urlsplit(url).path}")
            check(method.upper() == "GET" or (match and not responses), "Unexpected write")
            session.trust_env = False
            kwargs.update(timeout=20, allow_redirects=False)
            response = original(session, method, url, **kwargs)
            last_status = response.status_code
            check(last_status == 200, "Unsuccessful API request")
            if match:
                payload = response.json() if response.content and "json" in response.headers.get("content-type", "") else None
                if isinstance(payload, dict):
                    check("error" not in payload and payload.get("code", 0) == 0, "Business error")
                responses.append(payload)
            return response

        script = self.scripts / (name + ".py")
        # Keep arguments and script output in-process. Never print exception text, URLs or payloads.
        argv = [str(script), command, *args, "--url", self.qa.url, "--token=" + self.qa.token]
        log = io.StringIO()
        try:
            with (patch.object(sys, "argv", argv),
                  patch.object(requests.Session, "request", send),
                  patch("builtins.input", side_effect=RuntimeError("Unexpected batch operation")),
                  contextlib.redirect_stdout(log), contextlib.redirect_stderr(log)):
                try:
                    runpy.run_path(str(script), run_name="__main__")
                except SystemExit as exc:
                    check(exc.code in (0, None), "Script exited unsuccessfully")
            check(responses and "Error:" not in log.getvalue(), "Expected operation was not successful")
        except Exception as exc:
            status = f"HTTP {last_status}" if last_status else "no HTTP response"
            raise RuntimeError(f"{label} failed ({status}, {type(exc).__name__})") from None
        self.passed.add(number)
        print("PASS ", label, flush=True)
        return responses[-1]


def check_book(call, stamp, username, device):
    initial, book = "dispatch-" + stamp, "revised-" + stamp
    call(26, "ab", "get-personal-ab")
    call(36, "ab", "add-ab", "--ab-name", initial)
    call(37, "ab", "update-ab", "--ab-name", initial, "--ab-update-name", book, "--note", "QA")
    target = ("--ab-name", book)
    books = call(27, "ab", "view-ab", *target)
    check(books["total"] == 1 and books["data"][0]["name"] == book, "Book rename not persisted")

    call(33, "ab", "add-tag", *target, "--tag-name", "priority")
    call(34, "ab", "update-tag", *target, "--tag-name", "priority", "--tag-color", "0xFF00FF00")
    tags = call(29, "ab", "view-tag", *target)
    check(len(tags) == 1 and tags[0]["color"] == 0xFF00FF00, "Tag color mismatch")
    call(30, "ab", "add-peer", *target, "--peer-id", device, "--alias", "Desk", "--tags", "priority")
    call(32, "ab", "update-peer", *target, "--peer-id", device, "--alias", "Station", "--note", "QA")
    peers = call(28, "ab", "view-peer", *target, "--peer-id", device)
    check(peers["total"] == 1 and peers["data"][0]["alias"] == "Station", "Peer update not persisted")

    call(40, "ab", "add-rule", *target, "--rule-user", username, "--rule-permission", "ro")
    rules = call(39, "ab", "view-rule", *target)
    check(rules["total"] == 1 and rules["data"][0]["user"] == username, "Wrong rule recipient")
    rule = ("--rule-guid", rules["data"][0]["guid"])
    call(41, "ab", "update-rule", *target, *rule, "--rule-permission", "rw")
    check(call(39, "ab", "view-rule", *target)["data"][0]["rule"] == 2, "Rule did not change")
    call(42, "ab", "delete-rule", *target, *rule)
    check(call(39, "ab", "view-rule", *target)["total"] == 0, "Rule still visible")

    call(31, "ab", "delete-peer", *target, "--peer-id", device)
    check(call(28, "ab", "view-peer", *target)["total"] == 0, "Deleted book entry still visible")
    call(35, "ab", "delete-tag", *target, "--tag-name", "priority")
    check(call(29, "ab", "view-tag", *target) == [], "Deleted tag still visible")
    call(38, "ab", "delete-ab", *target)
    check(call(27, "ab", "view-ab", *target)["total"] == 0, "Deleted book still visible")


def check_roles(call, stamp, username):
    for script, base, role in [("admin-roles", 51, "qa-audit-"), ("control-roles", 58, "qa-control-")]:
        admin = script == "admin-roles"
        target = ("--name", role + stamp)
        extra = ("--type", "global", "--permissions", "audits.view") if admin else ()
        call(base + 2, script, "add", *target, *extra)
        rows = call(base, script, "view", *target)
        check(rows["total"] == 1 and rows["data"][0]["name"] == target[1], "Missing role")
        guid = ("--guid", rows["data"][0]["guid"])
        call(base + 3, script, "update", *guid, "--note", "QA")
        detail = call(base + 1, script, "view", *guid)
        check(detail["note"] == "QA", "Role update not persisted")
        if admin:
            call(56, script, "add-users", *target, "--users", username)
        else:
            call(65, script, "assign-users", *target, "--users", username)
        members = call(1, script, "view-users", *target)
        check(members["total"] == 1 and members["data"][0]["name"] == username, "Wrong role membership")
        if admin:
            call(57, script, "remove-users", *target, "--users", username)
        else:
            qa = call.qa
            endpoint = f"user/control-role/{qa.find('user', 'username', username)['id']}"
            personal = {"deny_keyboard": True, "deny_clipboard": False, "deny_file": False}
            role_deny = {"deny_keyboard": False, "deny_clipboard": True, "deny_file": True}
            qa.admin(endpoint, personal, method="PUT")
            qa.request(f"/api/control-roles/{guid[1]}", {"info": role_deny}, method="PUT", bearer=qa.token)
            empty = dict.fromkeys(qa.admin("control-capabilities")["supported"], False)
            personal = dict(empty, **personal)
            role_deny = dict(empty, **role_deny)
            for command, status in [("disable", 0), ("enable", 1)]:
                call(63, script, command, *target)
                check(call(59, script, "view", *guid)["status"] == status, "Control role status mismatch")
                restrictions = qa.admin(endpoint + "/effective")
                expected = {k: personal[k] or (bool(status) and role_deny[k]) for k in empty}
                check(restrictions["personal"] == personal and restrictions["effective"] == expected
                      and restrictions["role"] == {"guid": guid[1], "name": target[1],
                                                    "enabled": bool(status), "info": role_deny},
                      "Effective control limits do not match personal and assigned controls")
            call(64, script, "remove-users", "--users", username)
            check(qa.admin(endpoint + "/effective") == {"personal": personal, "role": None, "effective": personal},
                  "Removed control role still applied")
            qa.admin(endpoint, dict.fromkeys(personal, False), method="PUT")
            print("PASS  effective control limits reflect personal restrictions and active role", flush=True)
        check(call(1, script, "view-users", *target)["total"] == 0, "Role removal did not persist")
        call(base + 4, script, "delete", *target)
        check(call(base, script, "view", *target)["total"] == 0, "Deleted role still visible")


def reject_mixed_batch(qa, method, path, body):
    response = qa.http.request(method, qa.url + path, json=body, timeout=20,
                               allow_redirects=False, headers={"Authorization": "Bearer " + qa.token})
    check(response.status_code == 400 and response.json().get("error"), "Mixed batch was not rejected")


def check_log_batch(qa, resource, query, field, synthetic_id):
    path = f"{resource}/list{query}"
    current = qa.admin(path)
    check(current["total"] == 1 and current["list"][0][field] == synthetic_id,
          "Refusing to modify a log outside the synthetic fixture")
    row_id = current["list"][0]["id"]
    action = f"{resource}/batchDelete"
    rejected = qa.request("/api/admin/" + action, {"ids": [row_id, 2147483647]}, admin=True)
    retained = qa.admin(path)
    check(rejected["code"] == 101 and retained["total"] == 1 and retained["list"][0]["id"] == row_id,
          f"{resource} mixed selection failed to roll back")
    qa.admin(action, {"ids": [row_id, row_id]})
    check(qa.admin(path)["total"] == 0, f"{resource} duplicate selection did not delete exactly once")


def check_legacy_book(qa, login, account_id):
    session = qa.signin(login)
    guid = qa.request("/api/ab/personal", bearer=session)["guid"]
    check(guid == f"0-{account_id}-0", "Ungrouped personal book has an unexpected GUID")

    def save(**payload):
        qa.request("/api/ab", {"data": json.dumps(payload)}, bearer=session)

    def read():
        return json.loads(qa.request("/api/ab", bearer=session)["data"])

    peer = "qa-" + secrets.token_hex(5)
    save(peers=[{"id": peer, "alias": "Office", "tags": ["red"]}],
         tags=["red"], tag_colors=json.dumps({"red": 42}))
    save(peers=[{"id": peer, "alias": None}], tags=["red", "lab"])
    saved = read()
    check(json.loads(saved["tag_colors"]) == {"lab": 0, "red": 42}, "Legacy catalog colors changed")
    listed = qa.request(f"/api/ab/peers?ab={guid}", bearer=session)
    check(listed["total"] == 1 and listed["data"][0]["alias"] == "Office", "Legacy sparse peer changed")
    failed = qa.http.post(qa.url + "/api/ab", headers={"Authorization": f"Bearer {session}"},
                          json={"data": json.dumps({"peers": [], "tag_colors": "{"})},
                          allow_redirects=False, timeout=20)
    check(failed.status_code == 400 and read() == saved, "Malformed catalog changed a legacy book")
    save(tags=[], tag_colors=None)
    check(read()["peers"] == saved["peers"] and read()["tags"] == [], "Clearing tags changed peers")
    save(peers=[])
    check(read()["peers"] == [], "Legacy peer removal failed")


def check_account(qa, call, username, team, other_team):
    name = ("--name", username)
    unassigned = username + "-unassigned"
    login, account_id = qa.account(unassigned, 0)
    check(qa.find("user", "username", unassigned)["group_id"] == 0, "Explicit unassigned group was overwritten")
    check_legacy_book(qa, login, account_id)
    check_log_batch(qa, "login_log", f"?user_id={account_id}", "user_id", account_id)
    qa.admin("user/delete", {"id": account_id})
    password = secrets.token_urlsafe(20)
    call(5, "users", "new", *name, "--group_name", team, "--password=" + password)
    row = qa.find("user", "username", username)
    check(row["group_id"] == qa.find("group", "name", team)["id"] and row["group_name"] == team,
          "Account has wrong group")
    qa.admin("user/update", {"id": row["id"], "nickname": "QA", "remark": "First"})
    qa.admin("user/update", {"id": row["id"], "remark": "Second"})
    edited = qa.find("user", "username", username)
    check(edited["nickname"] == "QA" and edited["remark"] == "Second"
          and all(edited[field] == row[field] for field in ["status", "group_id", "is_admin", "email"]),
          "Partial updates lost account properties")
    qa.admin("user/update", {"id": row["id"], "nickname": "", "remark": "", "group_id": 0})
    cleared = qa.find("user", "username", username)
    check(not cleared["nickname"] and not cleared["remark"] and cleared["group_id"] == 0,
          "Explicit account clears did not persist")
    print("PASS  partial account edits preserve omitted fields and honor explicit clears", flush=True)
    for action, number, status in [("disable", 2, 2), ("enable", 3, 1)]:
        call(number, "users", action, *name)
        check(qa.find("user", "username", username)["status"] == status, "Account status not persisted")
        filtered = qa.admin(f"user/list?username={username}&status={status}&group_id=0")
        check(filtered["total"] == 1 and filtered["list"][0]["id"] == row["id"], "Wrong status filter")
        check(qa.admin(f"user/list?username={username}&status={3 - status}")["total"] == 0,
              "Account matched the opposite status")
        if status == 2:
            rejected = qa.request("/api/admin/deployment_token/create",
                                  {"name": "disabled-" + username, "default_user_id": row["id"]}, admin=True)
            check(rejected["code"] == 101, "Disabled deployment user accepted")
    for dest in [other_team, team]:
        call(14, "user-groups", "add-users", "--name", dest, "--users", username)
        members = call(1, "user-groups", "view-users", "--name", dest)
        check(any(u["name"] == username for u in members["data"]), "Group assignment not persisted")
    qa.signin({"username": username, "password": password})
    sessions = f"user_token/list?user_id={row['id']}&page=1&page_size=1"
    check(qa.admin(sessions)["total"] == 1, "Expected one synthetic login")
    call(9, "users", "force-logout", *name)
    check(qa.admin(sessions)["total"] == 0, "Synthetic login was not revoked")
    qa.admin("user/security", {"id": row["id"], "email_verification_enabled": True,
                               "login_device_verification_enabled": True})
    reject_mixed_batch(qa, "PUT", "/api/users/tfa/totp/enforce",
                       {"user_guids": [str(row["id"]), "2147483647"], "enforce": True})
    check(not qa.find("user", "username", username)["tfa_enforced"], "Partial TOTP policy update")
    print("PASS  TOTP policy batch rollback", flush=True)
    call(7, "users", "enable-2fa-enforce", *name, "--web-console-url", qa.url)
    call(8, "users", "disable-email-verification", *name)
    for reset in [False, True]:
        if reset:
            call(8, "users", "reset-2fa", *name)
        security = qa.find("user", "username", username)
        check(not security["email_verification_enabled"] and security["tfa_enforced"]
              and security["effective_tfa_required"]
              and security["login_device_verification_enabled"], "Account policies changed unexpectedly")
    call(7, "users", "disable-2fa-enforce", *name)
    check(not qa.find("user", "username", username)["tfa_enforced"], "TOTP policy not removed")


def check_deployment(qa, stamp, username, stations, policy):
    defaults = {"name": "enroll-" + stamp, "max_uses": 1, "default_user_id": qa.find("user", "username", username)["id"],
                "default_device_group_id": qa.find("device_group", "name", stations)["id"],
                "default_strategy_id": qa.find("strategy", "name", policy)["id"]}
    for key in ["default_user_id", "default_device_group_id", "default_strategy_id"]:
        rejected = qa.request("/api/admin/deployment_token/create", {**defaults, key: 2147483647}, admin=True)
        check(rejected["code"] == 101, "Unknown deployment target accepted")
    device = str(100000000 + secrets.randbelow(800000000))
    check(qa.admin(f"peer/list?id={device}")["total"] == 0, "Synthetic enrollment ID already present")
    form = {"id": device, "uuid": str(uuid.uuid4())}
    created = qa.admin("deployment_token/create", defaults)
    token_id = created["row"]["id"]
    detail = f"deployment_token/detail/{token_id}"
    failed = qa.request("/api/devices/cli", dict(form, strategy_name="missing-" + stamp), bearer=created["token"])
    check(isinstance(failed, str) and "strategy" in failed.lower(), "Missing policy did not reject assignment")
    check(qa.admin(detail)["used_count"] == 0 and qa.admin(f"peer/list?id={device}")["total"] == 0,
          "Failed assignment consumed quota or changed the device")
    result = qa.request("/api/devices/deploy", form, bearer=created["token"])
    check(result.get("result") == "OK" and qa.admin(detail)["used_count"] == 1, "Deployment retry failed")
    row = qa.find("peer", "id", device)
    check(row["user_id"] == defaults["default_user_id"] and row["group_id"] == defaults["default_device_group_id"]
          and qa.admin(f"peer/effective-strategy/{row['row_id']}")["source"] == "peer",
          "Token default owner, group or policy was not applied")
    qa.admin("peer/delete", {"row_id": row["row_id"]})
    qa.admin("deployment_token/delete", {"id": token_id})
    events = f"deployment_event/list?token_id={token_id}&peer_id={device}"
    history = qa.admin(events)
    expected = {"id", "token_id", "peer_id", "action", "result", "created_at"}
    check(history["total"] == 2 and all(set(r) == expected for r in history["list"])
          and [(r["action"], r["result"]) for r in history["list"]] == [("deploy", "OK"), ("assign", "ERROR")],
          "Deployment history did not preserve the failed attempt and successful retry")
    check(qa.admin(events + "&page=2&page_size=1")["list"] == [history["list"][1]]
          and qa.admin(events + "&action=assign&result=ERROR")["total"] == 1, "Deployment filters changed the page")
    print("PASS  deployment history after cleanup, scoped filters and redacted assignment failures", flush=True)
    print("PASS  deployment defaults, failed assignment rollback and one-use quota recovery", flush=True)


def check_selected_exports(qa):
    for kind in ("audit_conn", "audit_file", "audit_alarm", "login_log", "console-audit"):
        row = qa.admin(f"{kind}/list?page_size=1")["list"][0]
        selected = row["row_id" if kind == "audit_alarm" else "id"]
        path = f"/api/admin/{kind}/export?ids={selected}"
        text = qa.request(path, admin=True)
        records = list(csv.DictReader(io.StringIO(text.lstrip("\ufeff"))))
        check([r["id"] for r in records] == [str(selected)], "Selected audit export differs from the list")
        stale = qa.request(path + ",2147483647", admin=True)
        check(isinstance(stale, dict) and stale["code"] == 101, "Partial audit page was exported")
    print("PASS  selected CSV records and stale selection rejection across all five audit feeds", flush=True)


def check_file_totals(qa, device, device_uuid):
    files = [[f"qa-{number}.txt", number] for number in range(1, 26)]
    qa.request("/api/audit/file", {"id": device, "uuid": device_uuid, "peer_id": "fixture", "type": 0,
                                   "path": "/tmp/qa-preview", "info": {"num": len(files), "files": files}})
    query = f"?peer_id={device}&direction=sent&path=qa-preview"
    page = qa.admin("audit_file/list" + query)
    check(page["total"] == 1, "Synthetic audit report not found")
    row = page["list"][0]
    check(row["peer_id"] == device and row["file_count"] == 25 and row["size_bytes"] == "325"
          and not row["size_is_partial"] and row["files_truncated"] and len(row["files"]) == 10,
          "Capped file previews changed the aggregate size")
    text = qa.request("/api/admin/audit_file/export" + query, admin=True)
    export = list(csv.DictReader(io.StringIO(text.lstrip("\ufeff"))))
    check(len(export) == 1 and export[0]["size_bytes"] == "325" and export[0]["size_status"] == "complete"
          and export[0]["files_truncated"] == "true" and len(json.loads(export[0]["reported_files"])) == 10,
          "File audit CSV did not match the list")
    check_log_batch(qa, "audit_file", query, "peer_id", device)
    print("PASS  complete file audit totals and bounded previews in list and CSV", flush=True)


def check_policy_edits(qa, stamp, device, device_uuid, effective):
    def heartbeat(revision=0):
        return qa.request("/api/heartbeat", {"id": device, "uuid": device_uuid, "version": "1.5.5",
                                             "modified_at": revision})

    name = "patch-" + stamp
    key = "allow-remove-wallpaper"
    qa.admin("strategy/create", {"name": name, "status": 2, "config_options": {key: True},
                                 "extra": json.dumps({"origin": "qa"})})
    policy = qa.find("strategy", "name", name)["id"]
    target = {"target_type": "peer", "target_id": device}
    qa.admin("strategy_assignment/create", dict(target, strategy_id=policy))
    query = f"strategy_assignment/list?target_type=peer&target_id={device}"
    selected = qa.admin(query)["list"]
    check(len(selected) == 1 and selected[0]["strategy_id"] == policy, "Missing device assignment")
    assignment = selected[0]["id"]
    for endpoint, payload in [
        ("strategy/assign", target),
        ("strategy_assignment/create", dict(target, strategy_id=0)),
        ("strategy_assignment/update", dict(target, id=assignment, strategy_id=0)),
    ]:
        result = qa.request("/api/admin/" + endpoint, payload, admin=True)
        check(result["code"] == 101 and qa.admin(query)["list"] == selected,
              "Incomplete strategy form removed the current assignment")
    qa.admin("strategy/update", {"id": policy, "note": "Paused", "config_options": None})
    paused = qa.admin(f"strategy/detail/{policy}")
    check(paused["status"] == 2 and json.loads(paused["config_options"]) == {key: "Y"}
          and json.loads(paused["extra"]) == {"origin": "qa"} and qa.admin(effective) is None,
          "Note-only edit changed a paused policy")
    invalid = qa.request("/api/admin/strategy/update", {"id": policy, "status": 1, "extra": "{"}, admin=True)
    check(invalid["code"] == 101 and qa.admin(f"strategy/detail/{policy}") == paused,
          "Damaged policy input changed the saved policy")
    qa.admin("strategy/update", {"id": policy, "status": 1})
    waiting = {"state": "waiting", "changed_at": None}
    check(qa.admin(effective)["delivery"] == waiting, "Policy should wait for its first heartbeat")
    first = heartbeat()
    revision = first["modified_at"]
    check(revision and first["strategy"]["config_options"][key] == "Y", "Saved policy was not delivered")
    offered = qa.admin(effective)["delivery"]
    check(offered["state"] == "offered" and offered["changed_at"], "Missing first delivery observation")
    qa.admin("strategy/update", {"id": policy, "note": ""})
    check(qa.admin(effective)["revision"] == revision and not heartbeat(revision)["strategy"]["config_options"],
          "Note-only edits redelivered existing policy options")
    reported = qa.admin(effective)["delivery"]
    check(reported["state"] == "reported" and reported["changed_at"]
          and not heartbeat(revision)["strategy"]["config_options"] and qa.admin(effective)["delivery"] == reported,
          "Repeated heartbeat did not preserve the current observation")
    qa.admin("strategy/assign", dict(target, strategy_id=0))
    withdrawn = heartbeat(revision)
    check(qa.admin(effective) is None and withdrawn["modified_at"] == 0
          and withdrawn["strategy"]["config_options"] == {key: ""}
          and not heartbeat()["strategy"]["config_options"], "Withdrawal did not reset the presentation option")
    qa.admin("strategy/assign", dict(target, strategy_id=policy))
    check(qa.admin(effective)["delivery"] == waiting and heartbeat()["modified_at"] == revision
          and not heartbeat(revision)["strategy"]["config_options"], "Reassigned policy reused a stale report")
    qa.admin("strategy/update", {"id": policy, "config_options": {}, "extra": ""})
    check(qa.admin(effective)["delivery"] == waiting, "A changed policy reused a stale report")
    reset = heartbeat(revision)
    check(reset["modified_at"] != revision and reset["strategy"]["config_options"] == {key: ""}
          and not heartbeat(reset["modified_at"])["strategy"]["config_options"]
          and qa.admin(effective)["delivery"]["state"] == "reported", "Policy reset was not acknowledged")
    qa.admin("strategy/assign", dict(target, strategy_id=0))
    stale = qa.request("/api/admin/strategy_assignment/delete", {"id": assignment}, admin=True)
    check(qa.admin(query)["total"] == 0 and stale["code"] == 101, "Assignment removal was ambiguous")
    qa.admin("strategy/delete", {"id": policy})
    check(qa.admin(effective) is None, "Deleted policy still applies to the synthetic device")
    print("PASS  partial policy edits, withdrawal, reassign, reset and reported delivery revision", flush=True)


def check_device(qa, call, stamp, username, stations, policy):
    # Never delete the first QA device. It owns previous audit and personal address book fixtures.
    device = str(100000000 + secrets.randbelow(800000000))
    target = ("--id", device)
    check(call(21, "devices", "view", *target)["total"] == 0, "Device ID already exists")
    device_uuid = str(uuid.uuid4())
    result = qa.request("/api/sysinfo", {"id": device, "uuid": device_uuid, "hostname": "qa",
                        "os": "Windows", "username": "qa", "version": "1.5.5"})
    check(result == "SYSINFO_UPDATED", "Synthetic device unavailable")
    check_file_totals(qa, device, device_uuid)
    event = {"id": device, "uuid": device_uuid, "conn_id": secrets.randbelow(1000000) + 1}
    qa.request("/api/audit/conn", dict(event, action="new"))
    qa.request("/api/audit/conn", dict(event, action="close"))
    check_log_batch(qa, "audit_conn", f"?peer_id={device}", "peer_id", device)
    print("PASS  atomic cleanup and duplicate IDs for synthetic login, file and connection logs", flush=True)
    call(19, "device-groups", "add-devices", "--name", stations, "--ids", device)
    row = qa.find("peer", "id", device)
    check(row["group_id"] == qa.find("device_group", "name", stations)["id"], "Wrong device group")
    for field, value in [("device_name", "station-" + stamp), ("user_name", username)]:
        call(25, "devices", "assign", *target, "--assign_to", field + "=" + value)
        rows = call(21, "devices", "view", *target)
        check(rows["total"] == 1 and rows["data"][0][field] == value, "Assignment did not persist")

    call(43, "strategies", "list")
    check(call(44, "strategies", "view", "--name", policy)["name"] == policy, "Missing policy detail")
    for command, status in [("disable", 2), ("enable", 1)]:
        call(22 if command == "disable" else 23, "devices", command, *target)
        check(qa.find("peer", "id", device)["status"] == status, "Device status not persisted")
        call(45, "strategies", command, "--name", policy)
        check(qa.find("strategy", "name", policy)["status"] == status, "Policy status not persisted")
    assignments = ("--peers", device, "--users", username, "--device-groups", stations)
    call(46, "strategies", "assign", "--name", policy, *assignments)
    effective = f"peer/effective-strategy/{row['row_id']}"
    reject_mixed_batch(qa, "POST", "/api/strategies/assign",
                       {"peers": [rows["data"][0]["guid"]], "users": ["2147483647"]})
    check(qa.admin(effective)["source"] == "peer", "Mixed unassignment changed the effective policy")
    print("PASS  strategy batch rollback", flush=True)
    for source, option, value in [
        ("peer", "--peers", device),
        ("user", "--users", username),
        ("device_group", "--device-groups", stations),
    ]:
        check(qa.admin(effective)["source"] == source, f"Missing {source} policy assignment")
        call(46, "strategies", "unassign", option, value)
    check(qa.admin(effective) is None, "Policy still assigned")
    check_policy_edits(qa, stamp, device, device_uuid, effective)

    check_book(call, stamp, username, device)
    call(20, "device-groups", "remove-devices", "--name", stations, "--ids", device)
    check(qa.find("peer", "id", device)["group_id"] == 0, "Device still assigned")
    call(19, "device-groups", "add-devices", "--name", stations, "--ids", device)
    call(46, "strategies", "assign", "--name", policy, *assignments)
    for action, body in [
        ("peer/update", {"row_id": row["row_id"], "group_id": 2147483647, "alias": "invalid"}),
        ("peer/batchDelete", {"row_ids": [row["row_id"], 2147483647]}),
    ]:
        result = qa.request("/api/admin/" + action, body, admin=True)
        check(result["code"] != 0, "Missing device or group should fail")
    current = qa.find("peer", "id", device)
    check(current["group_id"] == row["group_id"] and current["alias"] != "invalid"
          and qa.admin(effective)["source"] == "peer", "Failed device operation changed state")
    print("PASS  device edit and mixed delete rollback", flush=True)
    call(18, "device-groups", "delete", "--name", stations)
    check(call(15, "device-groups", "view", "--name", stations)["total"] == 0, "Deleted device group still visible")
    check(qa.find("peer", "id", device)["group_id"] == 0, "Deleted group retained its device")
    check(qa.admin(f"strategy_assignment/list?target_type=device_group&target_id={row['group_id']}")["total"] == 0,
          "Deleted group retained its policy")
    call(24, "devices", "delete", *target)
    check(call(21, "devices", "view", *target)["total"] == 0, "Deleted device still visible")
    check(qa.admin(f"strategy_assignment/list?target_type=peer&target_id={device}")["total"] == 0,
          "Deleted device retained its policy")


def verify_operations(qa, scripts, stamp, policy, *, qa_mail_sink=False):
    url = urlsplit(qa.url)
    check(qa.initialized_here and url.hostname == "127.0.0.1" and url.port and qa.token,
          "Official scripts require a freshly initialized loopback QA instance")
    call = OfficialScripts(qa, scripts)
    team, other, stations = "ops-" + stamp, "desk-" + stamp, "fleet-" + stamp
    username = "tech-" + stamp
    for number, kind in [(47, "conn"), (48, "file"), (49, "console"), (50, "alarm")]:
        call(number, "audits", "view-" + kind)
    check_selected_exports(qa)
    for group in [team, other]:
        call(11, "user-groups", "add", "--name", group)
    call(16, "device-groups", "add", "--name", stations)
    for category, name in [("group", team), ("device_group", stations)]:
        existing = qa.find(category, "name", name)
        for operation, body in [
            ("create", {"name": "  " + name + "  "}),
            ("update", {"id": existing["id"], "name": "   "}),
        ]:
            result = qa.request(f"/api/admin/{category}/{operation}", body, admin=True)
            check(result["code"] == 101, "An ambiguous group name was accepted")
        check(qa.find(category, "name", name)["id"] == existing["id"], "Group changed after rejected edit")
    print("PASS  user and device group names reject blank and duplicate edits", flush=True)
    call(12, "user-groups", "update", "--name", team, "--access-to", json.dumps([{"type": 1, "name": stations}]))
    call(17, "device-groups", "update", "--name", stations, "--note", "QA")
    fleet = call(15, "device-groups", "view", "--name", stations)["data"][0]
    check(fleet["note"] == "QA" and {"type": 0, "name": team} in fleet["allowed_incomings"],
          "Device group note or incoming grant did not persist")
    check_account(qa, call, username, team, other)
    check_roles(call, stamp, username)
    check_deployment(qa, stamp, username, stations, policy)
    check_device(qa, call, stamp, username, stations, policy)

    accounts = [username]
    if qa_mail_sink:
        smtp = qa.admin("config/smtp", {"name": "Isolated QA inbox", "host": "lumapier-qa-mail",
                                       "port": 1025, "from": "admin@example.test", "tls": "none"})
        qa.admin("config/smtp/enable", {"id": smtp["id"]})
        invitee = "invite-" + stamp
        result = call(6, "users", "invite", "--email", invitee + "@example.test", "--name", invitee,
                      "--group_name", team)
        check(result["delivered"] and qa.find("user", "username", invitee)["must_change_password"],
              "Invitation was not delivered to the isolated inbox")
        accounts.append(invitee)
    else:
        print("SKIP  M06 users.py invite requires --qa-mail-sink and the isolated SMTP capture service", flush=True)

    # Only delete the synthetic records created above. Verify the remaining link cleanup.
    call(12, "user-groups", "update", "--name", team, "--access-to", "[]")
    call(14, "user-groups", "add-users", "--name", other, "--users", username)
    call(13, "user-groups", "delete", "--name", other)
    released = qa.find("user", "username", username)
    check(released["group_id"] == 0 and not released["group_name"], "Deleted group retained its member")
    policy_query = f"strategy_assignment/list?target_type=user&target_id={released['id']}"
    check(qa.admin(policy_query)["total"] == 1, "Device cleanup changed the account's own policy")
    for account in accounts:
        call(4, "users", "delete", "--name", account)
        check(call(1, "users", "view", "--name", account)["total"] == 0, "Deleted account still visible")
    check(qa.admin(policy_query)["total"] == 0, "Deleted account retained its policy")
    call(13, "user-groups", "delete", "--name", team)
    for group in [other, team]:
        check(call(10, "user-groups", "view", "--name", group)["total"] == 0, "Deleted group still visible")
    print("PASS  deleted users, devices and groups release memberships and policies", flush=True)
    missing = set(OPERATIONS) - call.passed
    check(missing == (set() if qa_mail_sink else {6}), f"Missing official operations: {sorted(missing)}")
    print(f"PASS  {len(call.passed)}/65 distinct operations via 9 original RustDesk scripts", flush=True)
