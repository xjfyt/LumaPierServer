"""Check delegated administration on the disposable instance used by smoke_console.

For PostgreSQL validation, start the console against a fresh QA database, forward
its HTTP port to loopback, then run the normal smoke_console.py --empty-qa-port
command. This module uses the existing Console setup and signs in a temporary
operator through the client API. No account secrets are printed or written.

The PASS lines cover personal connection grants, named roles and filtered inventory, delegated status
changes and their audit trail, alarm listing and CSV, then partial and complete
revocation. The role objects are removed. Discard the QA database after the run
to remove the disposable groups, accounts, device and audit records.
"""

import csv
import io
import json
import secrets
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


def verify_roles(console):
    """Exercise the real management APIs, including both delegated write paths."""
    url = urlsplit(console.url)
    _check(url.hostname == "127.0.0.1" and url.port and console.token, "Expected initialized loopback QA")
    stamp = secrets.token_hex(4)
    team, lab = "help-" + stamp, "lab-" + stamp
    console.admin("group/create", {"name": team})
    console.admin("device_group/create", {"name": lab})
    team_id = console.find("group", "name", team)["id"]
    lab_id = console.find("device_group", "name", lab)["id"]
    login, operator_id = console.account("operator-" + stamp, team_id)
    _, target_id = console.account("member-" + stamp, team_id)
    _, protected_id = console.account("reviewer-" + stamp, team_id)
    device = {"id": str(100000000 + secrets.randbelow(800000000)), "uuid": str(uuid.uuid4())}
    console.request("/api/sysinfo", dict(device, os="Windows", version="1.5.5",
                                          hostname="qa-" + stamp, username="lab"))
    row_id = console.find("peer", "id", device["id"])["row_id"]
    console.admin("peer/update", {"row_id": row_id, "group_id": lab_id, "user_id": target_id})
    _check_personal_grants(console, login, operator_id, team, lab, device["id"])

    def scripted(path, body=None, method=None):
        return console.request("/api/" + path, body, method=method, bearer=console.token)

    def grant(name, role_type, permissions, member_id, **scope):
        data = dict(scope, name=name + "-" + stamp, type=role_type, permissions=permissions)
        guid = scripted("admin-roles", data)["guid"]
        scripted(f"admin-roles/{guid}/users", {"users": [str(member_id)]})
        result = scripted(f"users?admin_role_guid={guid}&current=1&pageSize=1")
        _check(result["total"] == 1 and result["data"][0]["guid"] == str(member_id),
               "Named role member filter returned an unexpected account")
        return guid

    audit = grant("review", 1, [1281], operator_id)
    inventory = grant("inventory", 3, [513, 517, 519], operator_id, device_groups=[lab])
    personal = grant("personal", 2, [257], protected_id)
    support = grant("support", 3, [257, 262], operator_id, user_groups=[team])

    actor = type(console)(url.port)
    actor.token = actor.signin(login)
    current = actor.admin("user/current")
    _check(set(current["route_names"]) == {"AuditReader", "DeviceGroupOperator", "ScopedAdministrator"},
           "Incomplete role union")
    _check(current["device_groups"] == [{"id": lab_id, "name": lab}], "Unexpected device group scope")
    rows = actor.admin(f"peer/list?group_id={lab_id}&os=Windows&order_by=id&order=desc")
    _check(rows["total"] == 1 and rows["list"][0]["group_name"] == lab, "Unexpected scoped inventory")
    print("PASS  admin role assignment, membership, combined permissions and scoped inventory", flush=True)

    path = f"delegated/groups/{team_id}/users"
    users = actor.admin(path)
    _check(users["total"] == 1 and users["list"][0]["id"] == target_id, "Privileged users entered delegated list")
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

    scripted(f"admin-roles/{support}/users", {"users": [str(operator_id)]}, method="DELETE")
    actor.token = actor.signin(login)
    _check(actor.request("/api/admin/" + path, admin=True)["code"] == 401, "Removed group access remained active")
    _check(actor.admin("audit_alarm/list?" + query)["total"] == 1, "Unrelated audit scope was revoked")
    scripted("admin-roles", {"guids": [audit, inventory, support, personal]}, method="DELETE")
    _check(actor.request("/api/admin/audit_alarm/list", admin=True)["code"] == 401, "Audit scope not revoked")
    actor.http.close()
    print("PASS  independent membership removal and role deletion", flush=True)
