"""Check the device directory on a separate, disposable PostgreSQL installation.

LUMAPIER_DIRECTORY_QA=isolated-postgresql python3 -B tools/smoke_device_directory.py --empty-qa-port 35114

Use the smoke_console.py Python environment and a fresh, uninitialized instance
with legacy device reports enabled only for the synthetic fixtures. The console
must be forwarded to loopback. Discard the database after the run.
"""

import argparse
import json
import os
import secrets
from urllib.parse import urlencode
import uuid

if __package__:
    from .smoke_console import Console, check
else:
    from smoke_console import Console, check


PREFERENCES = "/api/device-preferences"


def request(qa, path, token, body=None, *, status=200, console=False):
    """Verify cache policy and the API's HTTP status without logging response data."""
    headers = {"api-token": token} if console else {"Authorization": "Bearer " + token}
    response = qa.http.request("GET" if body is None else "POST", qa.url + path,
                               json=body, headers=headers,
                               allow_redirects=False, timeout=20)
    check(response.status_code == status, f"{path.split('?')[0]} HTTP {response.status_code}")
    check("no-store" in response.headers.get("cache-control", ""), "Missing no-store")
    return response.json()


def directory(qa, token, scope="owned", **filters):
    query = urlencode(dict(scope=scope, **filters))
    result = request(qa, "/api/peers?" + query, token)
    check(result["scope"] == scope and result["as_of"] > 0, "Missing directory scope or timestamp")
    return result


def report(qa, uid, group, hostname):
    device = {"id": str(100000000 + secrets.randbelow(800000000)), "uuid": str(uuid.uuid4())}
    # A heartbeat or sysinfo report alone does not give a device a stable GUID for import.
    enrollment = qa.admin("deployment_token/create", {
        "name": hostname, "max_uses": 1, "scopes": ["deploy"],
        "default_user_id": uid, "default_device_group_id": group,
    })
    try:
        deployed = qa.request("/api/devices/deploy", device, bearer=enrollment["token"])
        check(deployed.get("result") == "OK", "Synthetic device enrollment failed")
    finally:
        qa.admin("deployment_token/delete", {"id": enrollment["row"]["id"]})
    info = dict(device, hostname=hostname, os="Windows", username="tester", version="1.5.5")
    check(qa.request("/api/sysinfo", info) == "SYSINFO_UPDATED", "Inventory report rejected")
    row = qa.find("peer", "id", device["id"])
    check(row["user_id"] == uid and row["group_id"] == group, "Enrollment did not assign the device")
    return device, row["row_id"]


def verify_preflight(qa, client, native, device, row, hostname, second_id):
    issued = client.admin("developer/keys", {"name": "inventory", "scopes": ["devices:read"]})
    key = issued["key"]
    base = "/api/v1/devices"
    device_id = device["id"]

    def preflight(online, reason):
        result = request(qa, f"{base}/{row}/preflight", key)
        check(result == {"data": {
            "id": device_id, "row_id": row, "online": online, "relationship": "owner",
            "reason": reason, "capabilities": {"inventory": True, "remote_control": False, "screen_view": False}
        }}, "Unexpected inventory-only preflight")

    try:
        preflight(False, "device_unreported")
        qa.request("/api/heartbeat", dict(device, version="1.5.5", modified_at=0))
        preflight(True, "interactive_authorization_required")
        check(directory(qa, native, exact_id=device_id)["data"][0]["online"], "Heartbeat missing from directory")
        for query in ({"name": hostname}, {"id": device_id}):
            match = qa.request(base + "?" + urlencode(query), bearer=key)
            check(match["total"] == 1 and match["data"][0]["row_id"] == row
                  and match["data"][0]["online"], "Inventory filter or presence mismatch")
        both = qa.request(base + "?" + urlencode({"name": hostname, "id": second_id}), bearer=key)
        check(both["total"] == 0, "Inventory filters must intersect")
    finally:
        client.admin(f"developer/keys/{issued['metadata']['id']}/revoke", {})
    print("PASS  devices:read filters and inventory-only preflight before and after heartbeat", flush=True)


def verify_preferences(qa, client, native, device_id, second_id):
    def read(target):
        return request(qa, PREFERENCES + "?id=" + target, native)

    check(read(device_id)["version"] == 0, "Unexpected initial preference")
    create = {"id": device_id, "expected_version": 0, "favorite": True, "alias": " 书房 ",
              "note": " 本地回归 ", "tags": [" 常用 ", "常用", "办公"]}
    first = request(qa, PREFERENCES, native, create)
    check(first == read(device_id) == {"id": device_id, "favorite": True, "alias": "书房",
                                       "note": "本地回归", "tags": ["常用", "办公"], "version": 1},
          "Unicode normalization or tag deduplication failed")
    edit = {"id": device_id, "expected_version": 1, "note": "已测试"}
    updated = request(qa, PREFERENCES, client.token, edit, console=True)
    stale = request(qa, PREFERENCES, native, create, status=409)
    check(stale["error"] == "preference_conflict" and read(device_id) == updated == dict(first, version=2, note="已测试"),
          "Partial update lost data or a stale write was accepted")
    owned = directory(qa, native, exact_id=device_id)["data"][0]
    personal = client.find("my/peer", "id", device_id)
    check(owned["preference"] == updated and owned["note"] == personal["alias"] == updated["alias"]
          and personal["preference"] == {"version": 2, "favorite": True, "alias": updated["alias"]},
          "Personal inventory and native device preference disagree")
    fleet = qa.find("peer", "id", device_id)
    check("preference" not in fleet and fleet["alias"] != updated["alias"], "Personal metadata in fleet view")
    print("PASS  Unicode preferences, cross-client edits, stale version and fleet separation", flush=True)

    legacy = {"peers": [{"id": device_id, "alias": "Previous label", "sameServer": True},
                        {"id": second_id, "alias": "Second desk", "sameServer": True}], "tags": []}
    qa.request("/api/ab", {"data": json.dumps(legacy)}, bearer=native)
    path = PREFERENCES + "/import"
    preview = request(qa, path, client.token, console=True)
    check(preview["preview"] and preview["eligible"] == preview["existing"] == 1
          and preview["inserted"] == read(second_id)["version"] == 0, "Unexpected import preview")
    applied = request(qa, path, client.token, {"confirm": True}, console=True)
    again = request(qa, path, native, {"confirm": True})
    check(not applied["preview"] and applied["inserted"] == applied["existing"] == 1
          and again["inserted"] == 0 and read(second_id)["alias"] == "Second desk"
          and read(device_id) == updated, "Import changed an existing preference or repeated a write")
    print("PASS  same-server legacy preference preview, confirmed import and repeat", flush=True)


def verify(qa, client):
    qa.setup()
    check(qa.initialized_here and qa.admin("backups")["database"] == "postgresql",
          "Expected a newly initialized PostgreSQL instance")
    stamp = secrets.token_hex(4)
    owner, uid = qa.account("desk-" + stamp, 1)
    name = "office-" + stamp
    qa.admin("group/create", {"name": name})
    group = qa.find("group", "name", name)["id"]
    member, _ = qa.account("viewer-" + stamp, group)
    qa.admin("device_group/create", {"name": name})
    lab = qa.find("device_group", "name", name)["id"]
    native, other = qa.signin(owner), qa.signin(member)
    auth = client.admin("login", owner)
    client.token = auth["token"]
    current = qa.request("/api/currentUser", {}, bearer=native)
    check(auth["guid"] == client.admin("user/current")["guid"] == current["guid"] == str(uid)
          and qa.admin("user/current")["guid"] != str(uid), "Console and native account IDs disagree")
    print("PASS  console login/current and native currentUser share the account ID", flush=True)

    hostname = "primary-" + stamp
    primary, row = report(qa, uid, lab, hostname)
    second, row2 = report(qa, uid, lab, "workstation-" + stamp)
    owned = directory(qa, native)
    check(owned["total"] == 2 and [d["row_id"] for d in owned["data"]] == [row, row2]
          and all(d["owned"] and d["owner_guid"] == str(uid) for d in owned["data"]), "Wrong owner or row ID")
    check(directory(qa, native, current=2, pageSize=1)["data"][0]["id"] == second["id"]
          and directory(qa, native, exact_id=second["id"], pageSize=1)["total"] == 1
          and directory(qa, other)["total"] == 0, "Directory scope, pagination or exact lookup failed")
    print("PASS  owned directory, pagination and exact device lookup", flush=True)
    verify_preflight(qa, client, native, primary, row, hostname, second["id"])
    verify_preferences(qa, client, native, primary["id"], second["id"])

    grant = f"connection-grants/{group}/{lab}"
    qa.admin(grant, method="PUT")
    try:
        shared = directory(qa, other, "accessible")
        check(directory(qa, other)["total"] == 0 and shared["total"] == len(shared["data"]) == 2
              and all(not d["owned"] and "owner_guid" not in d and "preference" not in d for d in shared["data"]),
              "Shared scope contains owner-only data")
    finally:
        qa.admin(grant, method="DELETE")
    check(directory(qa, other, "accessible")["total"] == 0, "Grant still active after revocation")
    print("PASS  group access, private metadata separation and revocation", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--empty-qa-port", type=int, required=True)
    args = parser.parse_args()
    if os.environ.get("LUMAPIER_DIRECTORY_QA") != "isolated-postgresql":
        parser.error("Requires LUMAPIER_DIRECTORY_QA=isolated-postgresql")
    qa, client = Console(args.empty_qa_port), Console(args.empty_qa_port)
    try:
        verify(qa, client)
    finally:
        qa.http.close()
        client.http.close()


if __name__ == "__main__":
    main()
