#!/usr/bin/env python3
"""Smoke & integration test for panel_probe_mcp.py (Stdio + Streamable HTTP with Bearer auth)."""

import http.server
import json
import subprocess
import sys
import threading
import urllib.error
import urllib.request
from pathlib import Path

MCP_DIR = Path(__file__).resolve().parent
MCP_SCRIPT = MCP_DIR / "panel_probe_mcp.py"
sys.path.insert(0, str(MCP_DIR))
import panel_probe_mcp  # noqa: E402

RECORDED_REQUESTS: list[dict] = []


class MockHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        pass

    def _handle(self, method: str) -> None:
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length).decode("utf-8") if length > 0 else ""
        RECORDED_REQUESTS.append(
            {
                "method": method,
                "path": self.path,
                "auth": self.headers.get("Authorization", ""),
                "body": json.loads(raw) if raw else None,
            }
        )
        if self.path == "/api/admin/auth/login":
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Set-Cookie", "pp_session=test-tok-123; Path=/; HttpOnly")
            self.end_headers()
            self.wfile.write(json.dumps({"ok": True, "username": "admin"}).encode())
            return

        if self.path == "/api/admin/nodes":
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps({"items": [{"id": "n1", "name": "hk-1"}]}).encode())
            return

        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"ok": True}).encode())

    def do_GET(self):
        self._handle("GET")

    def do_POST(self):
        self._handle("POST")


def rpc(proc: subprocess.Popen, req_id: int | None, method: str, params: dict | None = None):
    msg: dict = {"jsonrpc": "2.0", "method": method}
    if req_id is not None:
        msg["id"] = req_id
    if params is not None:
        msg["params"] = params
    assert proc.stdin is not None and proc.stdout is not None
    proc.stdin.write(json.dumps(msg) + "\n")
    proc.stdin.flush()
    if req_id is None:
        return None
    line = proc.stdout.readline()
    return json.loads(line)


def http_post(url: str, payload: dict, token: str | None = None) -> tuple[int, dict]:
    headers = {"Content-Type": "application/json"}
    if token is not None:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, data=json.dumps(payload).encode(), headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=5) as resp:
            raw = resp.read()
            return resp.status, (json.loads(raw.decode()) if raw else {})
    except urllib.error.HTTPError as exc:
        return exc.code, json.loads(exc.read().decode())


def test_stdio(mock_port: int) -> int:
    proc = subprocess.Popen(
        [sys.executable, str(MCP_SCRIPT)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        init_res = rpc(proc, 1, "initialize", {"protocolVersion": "2024-11-05", "capabilities": {}})
        assert init_res["result"]["serverInfo"]["name"] == "panel-probe-mcp"
        rpc(proc, None, "notifications/initialized")

        tools_res = rpc(proc, 2, "tools/list")
        tools = tools_res["result"]["tools"]
        assert len(tools) >= 50

        cfg_res = rpc(
            proc,
            3,
            "tools/call",
            {"name": "panel_configure", "arguments": {"base_url": f"http://127.0.0.1:{mock_port}"}},
        )
        assert not cfg_res["result"]["isError"]

        login_res = rpc(
            proc,
            4,
            "tools/call",
            {"name": "panel_login", "arguments": {"username": "admin", "password": "secret"}},
        )
        assert not login_res["result"]["isError"]

        nodes_res = rpc(proc, 5, "tools/call", {"name": "list_nodes", "arguments": {}})
        assert not nodes_res["result"]["isError"]
        assert "hk-1" in nodes_res["result"]["content"][0]["text"]
        assert RECORDED_REQUESTS[-1]["auth"] == "Bearer test-tok-123"
        return len(tools)
    finally:
        proc.terminate()
        proc.wait(timeout=5)


def test_http(mock_port: int) -> None:
    # Verify fail-closed when MCP_AUTH_TOKEN is missing
    try:
        panel_probe_mcp.create_http_server("127.0.0.1", 0, "/mcp", "", allow_unauthenticated=False)
        raise AssertionError("Expected ValueError when auth_token is empty")
    except ValueError:
        pass

    mcp_server = panel_probe_mcp.create_http_server(
        "127.0.0.1", 0, "/mcp", auth_token="mcp-secret-token"
    )
    mcp_port = mcp_server.server_address[1]
    t = threading.Thread(target=mcp_server.serve_forever, daemon=True)
    t.start()
    try:
        base = f"http://127.0.0.1:{mcp_port}"
        with urllib.request.urlopen(f"{base}/healthz", timeout=5) as resp:
            assert resp.status == 200
            assert json.loads(resp.read().decode())["ok"] is True

        # Missing / invalid Bearer token -> 401
        code, _ = http_post(f"{base}/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        assert code == 401
        code, _ = http_post(
            f"{base}/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/list"}, token="wrong"
        )
        assert code == 401

        # Valid Bearer token -> 200
        code, body = http_post(
            f"{base}/mcp",
            {"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
            token="mcp-secret-token",
        )
        assert code == 200
        assert len(body["result"]["tools"]) >= 50

        # Notification -> 202
        code, _ = http_post(
            f"{base}/mcp",
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            token="mcp-secret-token",
        )
        assert code == 202

        # Tool call against mock panel-server
        code, _ = http_post(
            f"{base}/mcp",
            {
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "panel_configure",
                    "arguments": {"base_url": f"http://127.0.0.1:{mock_port}", "token": "test-tok-123"},
                },
            },
            token="mcp-secret-token",
        )
        assert code == 200
        code, body = http_post(
            f"{base}/mcp",
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "list_nodes", "arguments": {}}},
            token="mcp-secret-token",
        )
        assert code == 200
        assert "hk-1" in body["result"]["content"][0]["text"]
    finally:
        mcp_server.shutdown()
        mcp_server.server_close()


def main() -> None:
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), MockHandler)
    port = server.server_address[1]
    t = threading.Thread(target=server.serve_forever, daemon=True)
    t.start()
    try:
        tool_count = test_stdio(port)
        test_http(port)
        print(f"OK: {tool_count} MCP tools verified (Stdio + Streamable HTTP with Bearer auth)")
    finally:
        server.shutdown()
        server.server_close()


if __name__ == "__main__":
    main()
