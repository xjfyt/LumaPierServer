"""Check delegated administration on the disposable instance used by smoke_console.

For PostgreSQL validation, start the console against a fresh QA database, forward
its HTTP port to loopback, then run the normal smoke_console.py --empty-qa-port
command. This module uses the existing Console setup and signs in a temporary
operator through the client API. No account secrets are printed or written.

The PASS lines cover personal connection grants, named roles and filtered inventory, delegated status
changes and their audit trail, alarm listing and CSV, then partial and complete
revocation. Successful checks remove their roles, groups, accounts and devices.
Discard the QA database after the run to remove audit records and test metadata.
"""

import csv
import io
import json
import secrets
import time
from urllib.parse import urlencode, urlsplit
import uuid


def _check(condition, message):
    if not condition:
        raise RuntimeError(message)


def _check_personal_grants(console, login, operator_id, team, lab, device_id):
    member = type(console)(urlsplit(console.url).port)
    member.token = member.signin(login)
    path = f"connection-rules/2/{operator_id}"
    view = "my/peer/accessible/list?" + urlencode({"id": device_id, "exact_id": "true", "page_size": 1})
    target = {"username": login["username"], "device_id": device_id}
    grants = [{"type": 0, "name": team}, {"type": 1, "name": lab}]
    changes = {"allowed_outgoings": grants}
    denied = member.request("/api/admin/" + path, changes, method="PUT", admin=True)
    _check(denied["code"] == 401 and member.admin(view)["total"] == 0, "Member grant boundary failed")
    saved = console.admin(path, changes, method="PUT")
    _check(saved == dict(changes, allowed_incomings=[]), "Unexpected personal grants")
    invalid = {"allowed_outgoings": [grants[1], {"type": 0, "name": team + "-missing"}]}
    result = console.request("/api/admin/" + path, invalid, method="PUT", admin=True)
    _check(result["code"] == 101 and console.admin(path) == saved, "Personal grants changed after failed update")
    _check(console.admin("connection-grants/preview", target)["allowed"], "Missing personal grant")
    page = member.admin(view)
    fields = {"id", "hostname", "alias", "group_id", "group_name", "os", "version", "last_online_time"}
    _check(page["total"] == 1 and set(page["list"][0]) == fields and page["list"][0]["group_name"] == lab,
           "Unexpected accessible device fields")
    _check(member.admin(view + "&page=2")["list"] == [], "Unexpected second page")
    console.admin(path, {"allowed_outgoings": []}, method="PUT")
    _check(member.admin(view)["total"] == 0 and not console.admin("connection-grants/preview", target)["allowed"],
           "Revoked personal grant still active")
    member.request("/api/logout", {}, bearer=member.token)
    print("PASS  personal connection rules, atomic edits, member directory and revocation", flush=True)


def _check_developer_api(console, stamp):
    _check(console.initialized_here, "Developer checks require a new QA instance")

    def issue(account, scopes):
        available = {row["id"] for row in account.admin("developer/scopes")}
        _check(scopes <= available, "Expected developer scopes missing")
        issued = account.admin("developer/keys", {"name": "qa-" + stamp, "scopes": sorted(scopes),
                                                  "expires_at": int(time.time()) + 600})
        key_id = issued["metadata"]["id"]
        listed = [row for row in account.admin("developer/keys") if row["id"] == key_id]
        _check(len(listed) == 1 and set(listed[0]["scopes"]) == scopes and "key" not in listed[0],
               "Developer key metadata or scopes changed")

        def call(path, body=None, method=None):
            return account.request("/api/v1/" + path, body, method=method, bearer=issued["key"])["data"]

        def revoke():
            account.admin(f"developer/keys/{key_id}/revoke", {})
            _check(any(row["id"] == key_id and row["revoked_at"] > 0 for row in account.admin("developer/keys")),
                   "Developer key revocation missing")

        return call, revoke

    manage, revoke_admin = issue(console, {"users:read", "users:write", "devices:read", "devices:write",
                                           "device-groups:read", "device-groups:write", "strategies:read"})
    try:
        login = {"username": "sdk-" + stamp, "password": secrets.token_urlsafe(18)}
        account = manage("users", login)
        user_id = account["id"]
        _check(not account["is_admin"] and "password" not in account, "Unexpected developer account properties")
        manage(f"users/{user_id}", {"nickname": "Temporary operator"}, "PATCH")
        _check(manage(f"users/{user_id}")["nickname"] == "Temporary operator", "Developer user edit missing")
        group = manage("device-groups", {"name": "sdk-" + stamp, "note": "QA"})
        _check(group in manage("device-groups?page_size=100") and group["note"] == "QA", "Developer group missing")
        _check(manage("strategies?page_size=1"), "Expected a seeded strategy")
        device = str(100000000 + secrets.randbelow(800000000))
        _check(not manage("devices?id=" + device), "Synthetic developer device ID already present")
        console.request("/api/sysinfo", {"id": device, "uuid": str(uuid.uuid4()), "hostname": "sdk", "os": "Windows"})
        row_id = console.find("peer", "id", device)["row_id"]
        manage(f"devices/{row_id}", {"user_id": user_id, "group_id": group["id"], "alias": "QA"}, "PATCH")
        member = type(console)(urlsplit(console.url).port)
        member.token = member.signin(login)
        own, revoke_member = issue(member, {"profile:read", "devices:read", "address-books:read", "address-books:write"})
        try:
            assigned = manage(f"devices/{row_id}")
            visible = own("devices")
            _check(own("me")["id"] == user_id and assigned in visible
                   and all(row["user_id"] == user_id for row in visible),
                   "Developer account device scope mismatch")
            entry = own("address-books", {"id": device, "alias": "Front desk"})
            _check(own("address-books") == [entry], "Personal developer address book mismatch")
            for alias in ("desk", "QA"):
                page = member.admin("my/peer/list?alias=" + alias)
                _check(page["total"] == 1 and page["list"][0]["id"] == device
                       and page["list"][0]["alias"] == "Front desk", "Personal alias search failed")
            own(f"address-books/{entry['row_id']}", method="DELETE")
            _check(not own("address-books"), "Personal developer address entry retained")
        finally:
            revoke_member()
        member.request("/api/logout", {}, bearer=member.token)
        manage(f"devices/{row_id}", method="DELETE")
        manage(f"users/{user_id}", method="DELETE")
        console.admin("device_group/delete", {"id": group["id"]})
    finally:
        revoke_admin()
    print("PASS  developer API lifecycle across 10 scopes with disposable administrator and member keys", flush=True)


def _check_control_denies(console, scripted, login, member_id, device_id, stamp):
    fields = ["deny_keyboard", "deny_remote_printer", "deny_clipboard", "deny_file", "deny_audio",
              "deny_camera", "deny_terminal", "deny_tunnel", "deny_restart", "deny_recording",
              "deny_block_input", "deny_remote_modify", "deny_privacy_mode"]
    _check(console.admin("control-capabilities")["supported"] == fields, "Unexpected control fields")
    direct = f"user/control-role/{member_id}"
    empty = dict.fromkeys(fields, False)
    _check(console.admin(direct) == empty, "Expected a new QA member without personal restrictions")
    token = console.signin(login)

    def authorize():
        return console.request("/api/server/authorize-connection", {"id": device_id}, bearer=token)

    for index, field in enumerate(fields):
        single = dict(empty, **{field: True})
        console.admin(direct, single, method="PUT")
        _check(authorize() == {"allowed": True, "control_permissions": 1 << (index * 2)},
               "Unexpected authorization bit for " + field)
    stale = console.request("/api/admin/" + direct, dict(empty, expected_info=empty), method="PUT", admin=True)
    _check(stale["code"] == 101, "Stale personal controls replaced newer settings")
    legacy = {"deny_keyboard": False, "deny_clipboard": False, "deny_file": False}
    console.admin(direct, legacy, method="PUT")
    personal = dict(empty, deny_privacy_mode=True)
    _check(console.admin(direct) == personal, "Legacy edit removed an extended personal restriction")
    named = dict.fromkeys(fields, True)
    named["deny_privacy_mode"] = False
    guid = scripted("control-roles", {"name": "limits-" + stamp, "info": named})["guid"]
    path = "control-roles/" + guid
    scripted(path + "/users", {"user_guids": [str(member_id)]})
    scripted(path, {"info": dict.fromkeys(legacy, True)}, method="PUT")
    _check(scripted(path)["info"] == named, "Legacy role change discarded extended restrictions")
    for disabled, mask in [(False, 0x1555555), (True, 1 << 24), (False, 0x1555555)]:
        scripted("control-roles/enable", {"guids": [guid], "disable": disabled}, method="PUT")
        _check(authorize() == {"allowed": True, "control_permissions": mask}, "Control union mismatch")
        effective = console.admin(direct + "/effective")["effective"]
        _check(effective == (personal if disabled else dict.fromkeys(fields, True)), "Control summary mismatch")
    scripted("control-roles", {"guids": [guid]}, method="DELETE")
    _check(authorize() == {"allowed": True, "control_permissions": 1 << 24}, "Deleted role still active")
    console.admin(direct, dict(empty, expected_info=personal), method="PUT")
    _check(authorize() == {"allowed": True}, "Cleared personal restrictions still active")
    console.request("/api/logout", {}, bearer=token)
    print("PASS  13 API deny bits, role union, conflicts, legacy changes and removal", flush=True)


def verify_roles(console):
    """Exercise the real management APIs, including both delegated write paths."""
    url = urlsplit(console.url)
    _check(url.hostname == "127.0.0.1" and url.port and console.token, "Expected initialized loopback QA")
    stamp = secrets.token_hex(4)
    _check_developer_api(console, stamp)
    team, lab, staging = "help-" + stamp, "lab-" + stamp, "stage-" + stamp
    console.admin("group/create", {"name": team})
    console.admin("device_group/create", {"name": lab})
    console.admin("device_group/create", {"name": staging})
    team_id = console.find("group", "name", team)["id"]
    lab_id = console.find("device_group", "name", lab)["id"]
    staging_id = console.find("device_group", "name", staging)["id"]
    login, operator_id = console.account("operator-" + stamp, team_id)
    target, target_id = console.account("member-" + stamp, team_id)
    reviewer, protected_id = console.account("reviewer-" + stamp, team_id)
    device = {"id": str(100000000 + secrets.randbelow(800000000)), "uuid": str(uuid.uuid4())}
    _check(console.admin("peer/list?id=" + device["id"])["total"] == 0, "Synthetic role device ID already present")
    console.request("/api/sysinfo", dict(device, os="Windows", version="1.5.5",
                                          hostname="qa-" + stamp, username="lab"))
    row_id = console.find("peer", "id", device["id"])["row_id"]
    console.admin("peer/update", {"row_id": row_id, "group_id": lab_id, "user_id": target_id})
    _check_personal_grants(console, login, operator_id, team, lab, device["id"])

    def scripted(path, body=None, method=None):
        return console.request("/api/" + path, body, method=method, bearer=console.token)

    _check_control_denies(console, scripted, target, target_id, device["id"], stamp)

    def grant(name, role_type, permissions, member_id, **scope):
        data = dict(scope, name=name + "-" + stamp, type=role_type, permissions=permissions)
        guid = scripted("admin-roles", data)["guid"]
        scripted(f"admin-roles/{guid}/users", {"users": [str(member_id)]})
        result = scripted(f"users?admin_role_guid={guid}&current=1&pageSize=1")
        _check(result["total"] == 1 and result["data"][0]["guid"] == str(member_id),
               "Named role member filter returned an unexpected account")
        return guid

    audit = grant("review", 1, [1281, 1537, 2049], operator_id)
    inventory = grant("inventory", 3, [513, 515, 517, 519, 1025], operator_id, device_groups=[lab, staging])
    personal = grant("personal", 2, [257], protected_id)
    support = grant("support", 3, [257, 262, 769], operator_id, user_groups=[team])
    personal_token = console.signin(reviewer)
    own = console.request("/api/users?current=1", bearer=personal_token)
    _check(own["total"] == 1 and own["data"][0]["guid"] == str(protected_id), "Unexpected personal scope")
    console.request("/api/logout", {}, bearer=personal_token)

    actor = type(console)(url.port)
    actor.token = actor.signin(login)
    current = actor.admin("user/current")
    _check(set(current["route_names"]) == {"AuditReader", "DeviceGroupOperator", "ScopedAdministrator"},
           "Incomplete role union")
    _check({row["id"]: row["name"] for row in current["device_groups"]} == {lab_id: lab, staging_id: staging},
           "Unexpected device group scope")
    rows = actor.admin(f"peer/list?group_id={lab_id}&os=Windows&order_by=id&order=desc")
    _check(rows["total"] == 1 and rows["list"][0]["group_name"] == lab, "Unexpected scoped inventory")
    print("PASS  admin role assignment, membership, combined permissions and scoped inventory", flush=True)

    def delegated(path, body=None, method=None):
        return actor.request("/api/" + path, body, method=method, bearer=actor.token)

    role_path = "admin-roles/" + inventory
    scripted(role_path, {"device_groups": [staging]}, method="PUT")
    actor.token = actor.signin(login)
    _check(actor.admin("peer/list?id=" + device["id"])["total"] == 0
           and delegated("devices?id=" + device["id"])["total"] == 0
           and {row["id"] for row in actor.admin("user/current")["device_groups"]} == {staging_id},
           "Edited role retained access to the removed device group")
    console.admin("device_group/delete", {"id": staging_id})
    console.admin("device_group/create", {"name": staging})
    staging_id = console.find("device_group", "name", staging)["id"]
    actor.token = actor.signin(login)
    _check(scripted(role_path)["device_groups"] == []
           and "DeviceGroupOperator" not in actor.admin("user/current")["route_names"],
           "Recreated device group inherited a retired scope")
    scripted(role_path, {"device_groups": [lab, staging]}, method="PUT")
    actor.token = actor.signin(login)
    _check(actor.admin("peer/list?id=" + device["id"])["total"] == 1
           and delegated("devices?id=" + device["id"])["total"] == 1
           and {row["id"] for row in actor.admin("user/current")["device_groups"]} == {lab_id, staging_id},
           "Restored role scope did not refresh the assigned operator")
    print("PASS  role edits, retired device groups and explicit scope restoration", flush=True)

    for resource, expected in [("user-groups", {team}), ("device-groups", {lab, staging})]:
        groups = delegated(resource)["data"]
        _check({row["name"] for row in groups} == expected and all("allowed_incomings" not in row for row in groups),
               "Delegated group inventory differs from role scope")
    policies = delegated("strategies")
    _check(policies and all("config_options" not in row and "extra" not in row for row in policies),
           "Delegated policy view must contain metadata only")
    control = scripted("control-roles", {"name": "viewer-" + stamp})
    view = delegated("control-roles/" + control["guid"])
    _check(view["name"] == "viewer-" + stamp, "Delegated control role metadata missing")
    scripted("control-roles", {"guids": [control["guid"]]}, method="DELETE")

    def inventory_row():
        page = delegated("devices?id=" + device["id"])
        _check(page["total"] == 1 and page["data"][0]["id"] == device["id"], "Missing synthetic device")
        return page["data"][0]

    original = inventory_row()
    device_path = "devices/" + original["guid"] + "/"
    for action, status in [("disable", 2), ("enable", 1)]:
        delegated(device_path + action, method="POST")
        _check(inventory_row()["status"] == status, "Delegated device status did not persist")
    for destination, hostname in [(staging, "moved-" + stamp), (lab, original["device_name"])]:
        delegated(device_path + "assign", {"type": "device_group_name", "value": destination})
        delegated(device_path + "assign", {"type": "device_name", "value": hostname})
        moved = inventory_row()
        _check(moved["device_group_name"] == destination and moved["device_name"] == hostname,
               "Delegated device edit or group move did not persist")

    path = f"delegated/groups/{team_id}/users"
    users = actor.admin(path)
    _check(users["total"] == 1 and users["list"][0]["id"] == target_id, "Privileged users entered delegated list")
    selectable = console.admin(f"user/list?group_id={team_id}")["list"]
    _check([u["id"] for u in selectable if u["can_batch_group"]] == [target_id], "Protected account selectable")
    move = {"group_id": 0, "members": [{"id": target_id, "group_id": team_id}]}
    protected = dict(move, members=move["members"] + [{"id": protected_id, "group_id": team_id}])
    _check(console.request("/api/admin/user/batch-group", protected, admin=True)["code"] == 101
           and actor.admin(path)["total"] == 1, "Protected group move did not roll back")
    _check(actor.request("/api/admin/user/batch-group", move, admin=True)["code"] == 401,
           "Delegated operator moved accounts")
    _check(console.admin("user/batch-group", move)["updated"] == 1 and actor.admin(path)["total"] == 0,
           "Moved account retained delegated scope")
    console.admin("user/batch-group", {"group_id": team_id, "members": [{"id": target_id, "group_id": 0}]})
    _check(actor.admin(path)["total"] == 1, "Restored group member missing")

    grant_path = f"connection-grants/{team_id}/{lab_id}"
    preview = {"username": login["username"], "device_id": device["id"]}
    console.admin(grant_path, method="PUT")
    try:
        _check(console.admin("connection-grants/preview", preview)["allowed"], "Missing initial group grant")
        change = {"group_id": staging_id, "members": [{"id": row_id, "group_id": lab_id}]}
        _check(actor.request("/api/admin/peer/batch-group", change, admin=True)["code"] == 401,
               "Delegated operator used administrator batch route")
        _check(console.admin("peer/batch-group", change)["updated"] == 1
               and not console.admin("connection-grants/preview", preview)["allowed"],
               "Moved device retained group permissions")
        _check(console.request("/api/admin/peer/batch-group", change, admin=True)["code"] == 101,
               "Stale device selection was accepted")
        console.admin("peer/batch-group", {"group_id": lab_id, "members": [{"id": row_id, "group_id": staging_id}]})
        _check(console.admin("connection-grants/preview", preview)["allowed"]
               and console.find("peer", "id", device["id"])["user_id"] == target_id, "Device owner or grant changed")
    finally:
        console.admin(grant_path, method="DELETE")
    for action in ("roles.device_group", "roles.user_group"):
        logs = console.admin("console-audit/list?action=" + action)["list"]
        _check({"success", "failed"} <= {row["result"] for row in logs}, "Missing group move audit")
    print("PASS  administrator batch moves, stale selections, protected accounts, effective scope and audit", flush=True)

    denied = actor.request("/api/admin/" + path + "/status",
                           {"user_ids": [target_id, protected_id], "enabled": False},
                           method="PUT", admin=True)
    _check(denied["code"] == 401 and actor.admin(path)["list"][0]["status"] == 1,
           "Protected batch should fail without changing ordinary users")
    actor.admin(path + "/status", {"user_ids": [target_id], "enabled": False}, method="PUT")
    _check(actor.admin(path)["list"][0]["status"] == 2, "Delegated account disable failed")
    actor.request(f"/api/users/{target_id}/enable", method="POST", bearer=actor.token)
    _check(actor.admin(path)["list"][0]["status"] == 1, "Authorized script re-enable failed")
    query = urlencode({"operator": login["username"], "current": 1, "pageSize": 30})
    history = scripted("audits/console?" + query)
    _check(history["total"] >= 2 and all(row["operator"] == login["username"] for row in history["data"]),
           "Console history operator filter failed")
    _check(any(row["action"] == "delegation.user_status" and row["result"] == "success"
               for row in history["data"]), "Missing successful delegated status audit")
    print("PASS  scoped account writes, protected batch rollback and operator audit lookup", flush=True)

    conn_id = secrets.randbelow(900000) + 1
    details = json.dumps({"message": "qa_%_" + stamp})
    console.request("/api/audit/alarm", dict(device, typ=3, conn_id=conn_id, info=details))
    query = urlencode({"device": device["id"], "typ": 3, "conn_id": conn_id, "info": "qa_%_" + stamp})
    events = actor.admin("audit_alarm/list?" + query)
    _check(events["total"] == 1 and events["list"][0]["info"] == details, "Alarm filters failed")
    _check(not {"uuid", "nonce", "conn_audit_ref"}.intersection(events["list"][0]), "Alarm metadata leaked")
    export = actor.request("/api/admin/audit_alarm/export?" + query, admin=True)
    _check(isinstance(export, str), "Missing alarm CSV")
    records = list(csv.DictReader(io.StringIO(export.lstrip("\ufeff"))))
    _check(len(records) == 1 and records[0]["device_id"] == device["id"]
           and records[0]["info"] == details and records[0]["created_at_utc"]
           and records[0]["created_at_local"], "Alarm CSV differs from filtered records")
    print("PASS  alarm ingestion, literal search and time-zone-aware CSV export", flush=True)
    print("PASS  all 11 supported permissions across personal, group and global roles", flush=True)

    scripted(f"admin-roles/{support}/users", {"users": [str(operator_id)]}, method="DELETE")
    actor.token = actor.signin(login)
    _check(actor.request("/api/admin/" + path, admin=True)["code"] == 401, "Removed group access remained active")
    _check(actor.admin("audit_alarm/list?" + query)["total"] == 1, "Unrelated audit scope was revoked")
    scripted("admin-roles", {"guids": [audit, inventory, support, personal]}, method="DELETE")
    _check(actor.request("/api/admin/audit_alarm/list", admin=True)["code"] == 401, "Audit scope not revoked")
    actor.http.close()
    console.admin("peer/delete", {"row_id": row_id})
    for account_id in (operator_id, target_id, protected_id):
        console.admin("user/delete", {"id": account_id})
    for group_id in (lab_id, staging_id):
        console.admin("device_group/delete", {"id": group_id})
    console.admin("group/delete", {"id": team_id})
    print("PASS  independent membership removal and role deletion", flush=True)
