"""Run with python -B -m unittest discover -s tools/device-agent -v."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import unittest
from unittest.mock import patch

import devices

HERE = Path(__file__).parent.resolve()
KEY = "example-test-key-never-issued"
ROW = {
    "row_id": 7, "id": "007", "hostname": "test-host", "alias": "工作站",
    "online": True, "status": 1, "os": "Windows", "last_online_time": 123,
    "username": "not-in-output", "raw_field": "not-in-output",
}
PAGE = {"data": [ROW], "total": 2, "page": 1, "page_size": 1}
PREFLIGHT = {
    "row_id": 7, "id": "007", "online": True, "relationship": "owner",
    "reason": "interactive_authorization_required",
    "capabilities": {"inventory": True, "screen_view": False, "remote_control": False},
}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.paths.append(self.path)
        status, body = self.server.reply
        if self.headers.get("Authorization") != "Bearer " + KEY:
            status, body = 401, {}
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        if status == 302:
            self.send_header("Location", "/unexpected")
        self.end_headers()
        self.wfile.write(json.dumps(body).encode("utf-8"))

    def log_message(self, *_):
        pass


class InventoryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        cls.addClassCleanup(cls.http.server_close)
        thread = threading.Thread(target=cls.http.serve_forever, args=(0.02,), daemon=True)
        thread.start()
        cls.addClassCleanup(cls.http.shutdown)
        cls.env = {
            "RUSTDESK_CONSOLE_URL": f"http://127.0.0.1:{cls.http.server_port}/",
            "RUSTDESK_CONSOLE_API_KEY": KEY,
        }

    def setUp(self):
        self.http.paths = []
        self.http.reply = 200, PAGE
        self.enterContext(patch.dict(os.environ, self.env))

    def cli(self, *args, code=0):
        result = subprocess.run(
            [sys.executable, "-B", str(HERE / "devices.py"), *args],
            capture_output=True, text=True, timeout=10,
        )
        self.assertNotIn(KEY, result.stdout + result.stderr)
        self.assertNotIn("not-in-output", result.stdout + result.stderr)
        self.assertEqual(result.returncode, code, result.stderr)
        self.assertEqual(result.stderr, "")
        return json.loads(result.stdout)

    def test_list_counts_all_pages_for_disambiguation(self):
        page = self.cli("list", "--page-size", "1", "--name", "工作站", "--id", "007")
        self.assertEqual(page["data"][0]["id"], "007")
        self.assertEqual(set(page["data"][0]), set(devices.FIELDS))
        self.assertTrue(page["ambiguous"])
        self.assertEqual(page["next_page"], 2)
        self.assertEqual(self.http.paths, [
            "/api/v1/devices?page=1&page_size=1&name=%E5%B7%A5%E4%BD%9C%E7%AB%99&id=007"
        ])
        self.http.reply = 200, {**PAGE, "page": 2, "data": [{**ROW, "row_id": 8, "id": "008"}]}
        page = self.cli("list", "--page-size", "1", "--page", "2", "--name", "工作站")
        self.assertEqual(page["data"][0]["row_id"], 8)
        self.assertTrue(page["ambiguous"])
        self.assertIsNone(page["next_page"])

    def test_detail_and_preflight_are_read_only(self):
        self.http.reply = 200, {"data": ROW}
        self.assertEqual(self.cli("show", "7")["data"]["row_id"], 7)
        self.http.reply = 200, {"data": PREFLIGHT}
        self.assertEqual(self.cli("preflight", "7"), {"data": PREFLIGHT})
        self.assertEqual(self.http.paths, ["/api/v1/devices/7", "/api/v1/devices/7/preflight"])

    def test_exact_filters_preserve_spaces_and_special_characters(self):
        row = {**ROW, "alias": "A + B&test=#", "id": "test/1"}
        self.http.reply = 200, {**PAGE, "data": [row], "total": 1}
        result = devices.devices(page_size=1, name=row["alias"], device_id=row["id"])
        self.assertFalse(result["ambiguous"])
        self.assertIsNone(result["next_page"])
        self.assertEqual(self.http.paths, [
            "/api/v1/devices?page=1&page_size=1&name=A+%2B+B%26test%3D%23&id=test%2F1"
        ])

    def test_reject_invalid_filters_origins_and_methods_before_any_io(self):
        for origin in ("http://example.org", "https://u:p@example.org", "https://site/?x=1",
                       "https://site/prefix", "https://site#fragment", "https://site:foo", ""):
            with self.assertRaisesRegex(devices.DeviceError, "invalid_origin"):
                devices.connection(origin)
        for args in ({"page": 0}, {"page_size": 101}, {"name": "  "}, {"name": "名" * 86}):
            with self.assertRaises(devices.DeviceError):
                devices.devices(**args)
        for value in (0, True, -1, 2**31):
            with self.assertRaisesRegex(devices.DeviceError, "invalid_row_id"):
                devices.device(value)
        with patch.dict(os.environ, {"RUSTDESK_CONSOLE_API_KEY": ""}):
            with self.assertRaisesRegex(devices.DeviceError, "invalid_api_key"):
                devices.devices()
        self.cli("connect", KEY, code=2)
        self.cli("list", "--api-key", KEY, code=2)
        self.assertEqual(self.http.paths, [])

    def test_http_failures_never_expose_body_or_follow_redirects(self):
        for status in (302, 401, 403, 404, 500):
            self.http.reply = status, {"error": {"message": KEY}}
            self.assertEqual(self.cli("show", "7", code=1)["error"]["http_status"], status)
        self.assertEqual(self.http.paths, ["/api/v1/devices/7"] * 5)

    def test_reject_mismatched_or_unsafe_data(self):
        with self.assertRaisesRegex(devices.DeviceError, "unexpected_response"):
            devices.devices(page_size=1, name="unknown")
        self.http.reply = 200, {**PAGE, "total": 0}
        with self.assertRaisesRegex(devices.DeviceError, "page_changed"):
            devices.devices(page_size=1)
        for data in ({**ROW, "row_id": 4}, {**ROW, "alias": KEY}, {**ROW, "online": 1}):
            self.http.reply = 200, {"data": data}
            with self.assertRaisesRegex(devices.DeviceError, "unexpected_response"):
                devices.device(7)
        changed = {**PREFLIGHT["capabilities"], "remote_control": True}
        self.http.reply = 200, {"data": {**PREFLIGHT, "capabilities": changed}}
        with self.assertRaisesRegex(devices.DeviceError, "unexpected_response"):
            devices.preflight(7)

    @unittest.skipUnless(importlib.util.find_spec("mcp"), "optional MCP SDK is not installed")
    def test_stdio_round_trip(self):
        import asyncio
        from mcp import Client, StdioServerParameters

        async def exercise():
            params = StdioServerParameters(
                command=sys.executable, args=["-B", str(HERE / "mcp_stdio.py")], env=self.env,
            )
            async with Client(params, read_timeout_seconds=20) as client:
                tools = (await client.list_tools()).tools
                self.assertEqual({tool.name for tool in tools}, {
                    "list_devices", "get_device", "preflight_device",
                })
                for tool in tools:
                    self.assertTrue(tool.annotations.read_only_hint)
                    self.assertNotIn("url", tool.input_schema["properties"])
                result = await client.call_tool("list_devices", {"page_size": 1})
                self.assertFalse(result.is_error)
                self.assertTrue(result.structured_content["ambiguous"])
                self.http.reply = 200, {"data": PREFLIGHT}
                result = await client.call_tool("preflight_device", {"row_id": 7})
                self.assertEqual(result.structured_content["data"], PREFLIGHT)
                self.http.reply = 403, {"error": {"message": KEY}}
                result = await client.call_tool("get_device", {"row_id": 7})
                self.assertTrue(result.is_error)
                self.assertNotIn(KEY, str(result.content))
                self.assertIn("forbidden", result.content[0].text)

        asyncio.run(exercise())
