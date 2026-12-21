"""Read-only LumaPier device inventory. Shared by the JSON CLI and local MCP server."""

import argparse
import http.client
import json
import os
import sys
from urllib.parse import urlencode, urlsplit


MAX_ROW_ID = 2**31 - 1
MAX_RESPONSE = 1024 * 1024
FIELDS = {
    "row_id": int,
    "id": str,
    "alias": str,
    "hostname": str,
    "os": str,
    "status": int,
    "online": bool,
    "last_online_time": int,
}
HTTP_CODES = {
    400: "invalid_request",
    401: "unauthorized",
    403: "forbidden",
    404: "not_found",
    429: "rate_limited",
}


class DeviceError(Exception):
    """Only fixed codes and the HTTP status are safe to return to tool callers."""

    def __init__(self, code, status=None):
        super().__init__(code)
        self.error = {"code": code}
        if status is not None:
            self.error["http_status"] = status


def require(condition, code="unexpected_response"):
    if not condition:
        raise DeviceError(code)


def connection(origin):
    # Only a trusted operator can set the origin. Tools cannot override this or
    # supply arbitrary routes. http.client follows neither proxies nor redirects.
    require(origin and all(ch.isprintable() and not ch.isspace() for ch in origin)
            and not any(ch in origin for ch in "@?#%\\"), "invalid_origin")
    try:
        url = urlsplit(origin)
        host, port = url.hostname, url.port
    except ValueError:
        raise DeviceError("invalid_origin") from None
    require(host and port != 0 and url.path in ("", "/"), "invalid_origin")
    if url.scheme == "http" and host in ("127.0.0.1", "::1"):
        return http.client.HTTPConnection(host, port, timeout=10)
    require(url.scheme == "https", "invalid_origin")
    return http.client.HTTPSConnection(host, port, timeout=10)


def get(path):
    key = os.getenv("RUSTDESK_CONSOLE_API_KEY", "")
    require(key.isascii() and key.isprintable() and key and " " not in key, "invalid_api_key")
    origin = os.getenv("RUSTDESK_CONSOLE_URL", "")
    require(key not in origin, "invalid_origin")
    conn = connection(origin)
    try:
        conn.request("GET", "/api/v1/devices" + path, headers={
            "Authorization": "Bearer " + key,
            "Accept": "application/json",
        })
        with conn.getresponse() as response:
            if response.status != 200:
                raise DeviceError(HTTP_CODES.get(response.status, "http_error"), response.status)
            require(response.headers.get_content_type() == "application/json")
            raw = response.read(MAX_RESPONSE + 1)
            require(len(raw) <= MAX_RESPONSE, "response_too_large")
        result = json.loads(raw.decode("utf-8"))
        require(isinstance(result, dict) and "data" in result)
        require(key not in json.dumps(result, ensure_ascii=False))
        return result
    except (OSError, http.client.HTTPException):
        raise DeviceError("transport_error") from None
    except (ValueError, RecursionError):
        raise DeviceError("unexpected_response") from None
    finally:
        conn.close()


def valid_row(row_id):
    return type(row_id) is int and 1 <= row_id <= MAX_ROW_ID


def project(row, allowed):
    require(isinstance(row, dict) and valid_row(row.get("row_id")))
    require(all(type(row.get(k)) is kind for k, kind in allowed.items()))
    return {key: row[key] for key in allowed}


def devices(page=1, page_size=30, name=None, device_id=None):
    require(type(page_size) is int and 1 <= page_size <= 100, "invalid_page_size")
    require(type(page) is int and 1 <= page <= (2**63 - 1) // page_size, "invalid_page")
    params = {"page": page, "page_size": page_size}
    for field, value, limit in (("name", name, 255), ("id", device_id, 128)):
        if value is not None:
            require(isinstance(value, str) and value.strip() and value.isprintable()
                    and len(value.encode("utf-8")) <= limit, "invalid_filter")
            params[field] = value
    reply = get("?" + urlencode(params))
    total = reply.get("total")
    require(type(total) is int and total >= 0)
    require(type(reply.get("page")) is int and reply["page"] == page)
    require(type(reply.get("page_size")) is int and reply["page_size"] == page_size)
    require(isinstance(reply["data"], list) and len(reply["data"]) <= page_size)
    # Older APIs ignore unknown filters. Never treat an unfiltered result as an exact match.
    rows = [project(row, FIELDS) for row in reply["data"]]
    require(all(a["row_id"] < b["row_id"] for a, b in zip(rows, rows[1:])), "page_changed")
    for row in rows:
        require(name is None or name in (row["alias"], row["hostname"]))
        require(device_id is None or row["id"] == device_id)
    require(len(rows) == min(page_size, max(0, total - (page - 1) * page_size)), "page_changed")
    return {
        "data": rows,
        "page": page,
        "page_size": page_size,
        "total": total,
        "next_page": page + 1 if page * page_size < total else None,
        "ambiguous": total > 1,
    }


def device(row_id):
    require(valid_row(row_id), "invalid_row_id")
    row = project(get(f"/{row_id}")["data"], FIELDS)
    require(row["row_id"] == row_id)
    return {"data": row}


def preflight(row_id):
    require(valid_row(row_id), "invalid_row_id")
    row = project(get(f"/{row_id}/preflight")["data"], {
        "row_id": int, "id": str, "online": bool, "relationship": str,
        "capabilities": dict, "reason": str,
    })
    require(row["row_id"] == row_id)
    require(row["relationship"] in ("owner", "managed", "unassigned"))
    require(row["reason"] in (
        "device_disabled", "device_unreported", "device_offline", "not_owner",
        "interactive_authorization_required",
    ))
    capabilities = {"inventory": True, "remote_control": False, "screen_view": False}
    require(all(row["capabilities"].get(k) is v for k, v in capabilities.items()))
    row["capabilities"] = capabilities
    return {"data": row}


class Parser(argparse.ArgumentParser):
    def error(self, message):
        # Never echo arguments that might have been entered by mistake.
        raise DeviceError("invalid_arguments")


def main():
    parser = Parser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="command", required=True)
    listing = commands.add_parser("list", allow_abbrev=False, help="One page of authorized devices")
    listing.add_argument("--page", type=int, default=1)
    listing.add_argument("--page-size", type=int, default=30)
    listing.add_argument("--name", help="Exact alias or hostname")
    listing.add_argument("--id", dest="device_id", help="Exact remote ID, not the database row")
    for name in ("show", "preflight"):
        command = commands.add_parser(name, allow_abbrev=False)
        command.add_argument("row_id", type=int, help="Database row_id from list")
    try:
        args = vars(parser.parse_args())
        action = {"list": devices, "show": device, "preflight": preflight}[args.pop("command")]
        print(json.dumps(action(**args)))
        return 0
    except DeviceError as exc:
        print(json.dumps({"error": exc.error}))
        return 2 if exc.error["code"].startswith("invalid_") else 1


if __name__ == "__main__":
    sys.exit(main())
