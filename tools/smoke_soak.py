"""Bounded API soak for a fresh, disposable PostgreSQL instance on loopback.

LUMAPIER_SOAK_QA=isolated-postgresql python3 -B tools/smoke_soak.py --empty-qa-port 34114 --seconds 36

Use the same Python environment as smoke_console.py. Discard the isolated
database after the run. No direct database access, parallel workers or files.
"""

import argparse
import math
import os
import secrets
import time
import uuid


PORT = 34114
ORIGIN = f"http://127.0.0.1:{PORT}"
COUNTERS = ("users_total", "peers_total", "login_logs_total", "audit_conns_total",
            "audit_files_total", "active_connections_total")


class Mismatch(Exception):
    pass


def require(ok, reason):
    if not ok:
        raise Mismatch(reason)


class Traffic:
    """Measure response time separately from setup and application checks."""

    def __init__(self, session):
        self.session = session
        self.running = False
        self.attempts = self.timeouts = self.failures = self.cycles = 0
        self.samples = []
        self.phase = "preflight"

    def request(self, method, url, **options):
        from requests import Timeout

        require(url.startswith(ORIGIN + "/") and not self.session.trust_env, "Non-QA address or proxy")
        options.update(timeout=(2, 5), allow_redirects=False)
        # Never retry inserts, logins, or any operation that creates audit events.
        retry = self.running and (method == "GET" or url == ORIGIN + "/api/heartbeat")
        for attempt in range(3):
            require(self.attempts < 30000, "Request limit reached")
            self.attempts += 1
            start = time.monotonic()
            try:
                response = self.session.request(method, url, **options)
            except Timeout:
                self.timeouts += 1
                if not retry or attempt == 2:
                    raise
                time.sleep(1)
                continue
            if self.running:
                self.samples.append((time.monotonic() - start) * 1000)
            return response

    def report(self):
        errors = self.timeouts + self.failures
        if self.samples:
            ordered = sorted(self.samples)
            p95 = ordered[math.ceil(len(ordered) * 0.95) - 1]
            print(f"LATENCY steady_responses={len(ordered)} p95_ms={p95:.1f} max_ms={ordered[-1]:.1f}")
            if p95 > 1000:
                print("WARN  steady response p95 exceeded one second")
        print(f"RESULT cycles={self.cycles} requests={self.attempts} errors={errors} timeouts={self.timeouts} "
              f"error_rate_pct={100 * errors / max(self.attempts, 1):.3f}", flush=True)


def counters(qa):
    values = {}
    for line in qa.request("/metrics").splitlines():
        if line.startswith("rustdesk_console_") and "{" not in line:
            name, value = line.split()
            values[name.removeprefix("rustdesk_console_")] = int(value)
    require(values["db_up"] == 1, "Database is not ready")
    return {name: values[name] for name in COUNTERS}


def healthy(qa, boot=None):
    status = qa.request("/health")
    require(status["status"] == status["database"]["status"] == "ok", "Unhealthy service")
    require(status["start_time"] and (not boot or status["start_time"] == boot), "Service restarted")
    return status["start_time"]


def verify(qa, traffic, seconds):
    boot = healthy(qa)
    setup = qa.admin("setup/status")
    require(setup["initialized"] is False and setup["can_initialize"] is True
            and not any(counters(qa).values()), "Refusing to change a non-empty instance")
    traffic.phase = "setup"
    qa.setup()
    require(qa.initialized_here and qa.admin("backups")["database"] == "postgresql",
            "A disposable PostgreSQL database is required")
    stamp = secrets.token_hex(4)
    login, user_id = qa.account("soak-" + stamp, 1)
    token = qa.signin(login)
    first = 100000000 + secrets.randbelow(800000000)
    peers = [{"id": str(first + n), "uuid": str(uuid.uuid4())} for n in range(2)]
    for i, peer in enumerate(peers):
        report = dict(peer, version="1.5.5", hostname=f"soak-{i}", os="Windows")
        require(qa.request("/api/sysinfo", report) == "SYSINFO_UPDATED", "Inventory report rejected")
        row = qa.find("peer", "id", peer["id"])
        qa.admin("peer/update", {"row_id": row["row_id"], "user_id": user_id})
    device = peers[0]
    limits = {"deny_keyboard": False, "deny_clipboard": False, "deny_file": False, "deny_audio": True}
    role = qa.request("/api/control-roles", {"name": stamp, "info": limits}, admin=True)
    require(role["code"] == 0, "Control role not created")
    guid = role["data"]["guid"]
    assigned = qa.request(f"/api/control-roles/{guid}/users", {"user_guids": [str(user_id)]}, admin=True)
    require(assigned["code"] == 0, "Control role not assigned")
    role_path = f"user/control-role/{user_id}/effective"
    role = qa.admin(role_path)
    require(role["role"]["guid"] == guid and role["role"]["enabled"] is True
            and role["role"]["info"] == role["effective"] and not any(role["personal"].values())
            and [k for k, v in role["effective"].items() if v] == ["deny_audio"], "Unexpected restrictions")
    options = {"allow-remove-wallpaper": "Y"}
    qa.admin("strategy/create", {"name": stamp, "status": 1, "config_options": options})
    policy_id = qa.find("strategy", "name", stamp)["id"]
    qa.admin("strategy/assign", {"strategy_id": policy_id, "target_type": "peer", "target_id": device["id"]})
    policy_path = f"peer/effective-strategy/{qa.find('peer', 'id', device['id'])['row_id']}"
    event = dict(device, conn_id=1 + secrets.randbelow(1000000), session_id=1 + secrets.randbits(50))

    def heartbeat(revision, active=True):
        body = dict(device, version="1.5.5", modified_at=revision, conns=[event["conn_id"]] if active else [])
        reply = qa.request("/api/heartbeat", body, bearer=token)
        require(not reply.get("disconnect") and reply["strategy"]["config_options"] == ({} if revision else options)
                and reply["modified_at"] > 0 and (not revision or reply["modified_at"] == revision),
                "Unexpected policy delivery")
        return reply["modified_at"]

    def history(active):
        live = qa.admin("active_connection/list?page_size=1")
        require(live["total"] == len(live["list"]) == int(active), "Unexpected live connection count")
        if active:
            item = live["list"][0]
            require(item["conn_id"] == event["conn_id"] and item["peer_id"] == device["id"],
                    "Active connection changed")
        audit = qa.admin("audit_conn/list?page_size=1")
        require(audit["total"] == len(audit["list"]) == 1, "Connection audit count drift")
        item = audit["list"][0]
        require(item["conn_id"] == event["conn_id"] and item["peer_id"] == device["id"]
                and item["end_status"] == ("active" if active else "closed")
                and (item["close_time"] > 0) == (not active), "Connection audit does not match its state")
        return item["id"]

    traffic.phase = "initial report"
    require(qa.request("/api/audit/conn", dict(event, action="new"), bearer=token) is None,
            "Connection report rejected")
    revision = heartbeat(0)
    heartbeat(revision)
    policy = qa.admin(policy_path)
    require(policy["id"] == policy_id and policy["source"] == "peer" and policy["revision"] == revision
            and policy["delivery"]["state"] == "reported" and policy["delivery"]["changed_at"],
            "Missing policy acknowledgement")
    audit_id = history(True)
    baseline = counters(qa)
    require(baseline["login_logs_total"] >= 2 and baseline == {
        "users_total": 2, "peers_total": 2, "login_logs_total": baseline["login_logs_total"],
        "audit_conns_total": 1, "audit_files_total": 0, "active_connections_total": 1,
    }, "Unexpected fixture counts")
    start = next_health = time.monotonic()
    next_beat = start + 15
    end = start + seconds
    traffic.running = True
    try:
        while (tick := time.monotonic()) < end:
            if tick >= next_health:
                traffic.phase = "health"
                healthy(qa, boot)
                require(counters(qa) == baseline, "Database counters changed")
                print(f"HEALTH elapsed_s={int(tick - start)} cycles={traffic.cycles} database=ok "
                      f"active=1 audits=1 timeouts={traffic.timeouts}", flush=True)
                next_health += 60
            if tick >= next_beat:
                traffic.phase = "heartbeat"
                heartbeat(revision)
                next_beat += 15
            traffic.phase = "role and policy"
            require(qa.admin(role_path) == role and qa.admin(policy_path) == policy, "Role or policy changed")
            traffic.phase = "inventory pages"
            for page, peer in enumerate(peers, 1):
                rows = qa.admin(f"peer/list?order_by=id&order=asc&page_size=1&page={page}")
                require(rows["total"] == 2 and rows["page"] == page and len(rows["list"]) == 1
                        and rows["list"][0]["id"] == peer["id"] and rows["list"][0]["user_id"] == user_id,
                        "Pagination or ownership changed")
            traffic.phase = "audit and active connections"
            require(history(True) == audit_id, "Connection audit row changed")
            traffic.cycles += 1
            time.sleep(max(0, min(end, tick + 5) - time.monotonic()))
    finally:
        traffic.running = False
        qa.request("/api/audit/conn", dict(event, action="close"), bearer=token)
        heartbeat(revision, False)
    traffic.phase = "release"
    require(traffic.cycles >= 2 and history(False) == audit_id, "Incomplete run or missing closure")
    healthy(qa, boot)
    require(counters(qa) == dict(baseline, active_connections_total=0), "Final counts changed")
    qa.request("/api/logout", {}, bearer=token)
    qa.admin("logout", {})


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--empty-qa-port", type=int, choices=[PORT], required=True)
    parser.add_argument("--seconds", type=int, default=36)
    args = parser.parse_args()
    if os.environ.get("LUMAPIER_SOAK_QA") != "isolated-postgresql" or not 30 <= args.seconds <= 7200:
        parser.error("Requires LUMAPIER_SOAK_QA=isolated-postgresql and 30..7200 seconds")
    from requests import Timeout
    if __package__:
        from .smoke_console import Console
    else:
        from smoke_console import Console

    qa = Console(args.empty_qa_port)
    qa.http = traffic = Traffic(qa.http)
    try:
        verify(qa, traffic, args.seconds)
    except Exception as error:
        if not isinstance(error, Timeout):
            traffic.failures += 1
        # Never include URLs, server responses, or account details in CI logs.
        reason = str(error) if isinstance(error, Mismatch) else type(error).__name__
        raise SystemExit(f"FAIL  {traffic.phase} ({reason})") from None
    finally:
        traffic.session.close()
        traffic.report()
    print(f"PASS  {args.seconds}s PostgreSQL API soak, stable state and released connection")


if __name__ == "__main__":
    main()
