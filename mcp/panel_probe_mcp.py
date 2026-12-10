#!/usr/bin/env python3
"""
panel-probe MCP Server (Stdio + Streamable HTTP JSON-RPC 2.0, zero external dependencies).

Environment variables:
  PANEL_PROBE_URL          Base URL of panel-server (default: http://127.0.0.1:8080)
  PANEL_PROBE_ADMIN_PREFIX Admin path prefix (default: /admin -> /api/admin)
  PANEL_PROBE_TOKEN        Optional session token (pp_session / Bearer token)
  PANEL_PROBE_USERNAME     Optional username for automatic login
  PANEL_PROBE_PASSWORD     Optional password for automatic login
  PANEL_PROBE_INSECURE     Set to "1" or "true" to skip TLS verification

HTTP server mode environment variables:
  MCP_TRANSPORT            "stdio" (default) or "http"
  MCP_HOST                 Bind address in HTTP mode (default: 0.0.0.0)
  MCP_PORT                 Listen port in HTTP mode (default: 8090)
  MCP_PATH                 Streamable HTTP endpoint path (default: /mcp)
  MCP_AUTH_TOKEN           Required Bearer token for HTTP mode (unless --allow-unauthenticated)
"""

from __future__ import annotations

import argparse
import hmac
import http.cookiejar
import http.server
import json
import os
import ssl
import sys
import threading
import urllib.error
import urllib.parse
import urllib.request
import uuid
from typing import Any


PROTOCOL_VERSION = "2024-11-05"
SERVER_INFO = {"name": "panel-probe-mcp", "version": "0.1.0"}


class PanelClient:
    def __init__(self) -> None:
        self.base_url: str = os.environ.get("PANEL_PROBE_URL", "http://127.0.0.1:8080").rstrip("/")
        self.admin_prefix: str = os.environ.get("PANEL_PROBE_ADMIN_PREFIX", "/admin").strip() or "/admin"
        self.token: str = os.environ.get("PANEL_PROBE_TOKEN", "").strip()
        self.username: str = os.environ.get("PANEL_PROBE_USERNAME", "").strip()
        self.password: str = os.environ.get("PANEL_PROBE_PASSWORD", "")
        self.insecure: bool = os.environ.get("PANEL_PROBE_INSECURE", "").lower() in ("1", "true", "yes")
        self.cookie_jar = http.cookiejar.CookieJar()
        self._opener = self._build_opener()
        self._lock = threading.Lock()

    def _build_opener(self) -> urllib.request.OpenerDirector:
        handlers: list[urllib.request.BaseHandler] = [
            urllib.request.HTTPCookieProcessor(self.cookie_jar)
        ]
        if self.insecure:
            ctx = ssl.create_default_context()
            ctx.check_hostname = False
            ctx.verify_mode = ssl.CERT_NONE
            handlers.append(urllib.request.HTTPSHandler(context=ctx))
        return urllib.request.build_opener(*handlers)

    @property
    def api_prefix(self) -> str:
        prefix = self.admin_prefix
        if not prefix.startswith("/"):
            prefix = "/" + prefix
        prefix = prefix.rstrip("/")
        if prefix in ("", "/admin"):
            return "/api/admin"
        return f"{prefix}/api"

    def configure(
        self,
        base_url: str | None = None,
        admin_prefix: str | None = None,
        token: str | None = None,
        insecure: bool | None = None,
    ) -> dict[str, Any]:
        with self._lock:
            if base_url is not None:
                self.base_url = base_url.rstrip("/")
            if admin_prefix is not None:
                self.admin_prefix = admin_prefix.strip() or "/admin"
            if token is not None:
                self.token = token.strip()
            if insecure is not None:
                self.insecure = insecure
                self._opener = self._build_opener()
            return {
                "base_url": self.base_url,
                "admin_prefix": self.admin_prefix,
                "api_prefix": self.api_prefix,
                "has_token": bool(self.token),
                "insecure": self.insecure,
            }

    def login(self, username: str, password: str, totp_code: str = "") -> dict[str, Any]:
        with self._lock:
            self.username = username
            self.password = password
            payload: dict[str, Any] = {"username": username, "password": password}
            if totp_code:
                payload["totp_code"] = totp_code
            res = self._raw_request("POST", f"{self.api_prefix}/auth/login", body=payload, auto_login=False)
            for cookie in self.cookie_jar:
                if cookie.name == "pp_session" and cookie.value:
                    self.token = cookie.value
                    break
            return res

    def _raw_request(
        self,
        method: str,
        path: str,
        query: dict[str, Any] | None = None,
        body: Any = None,
        auto_login: bool = True,
    ) -> Any:
        if not path.startswith("/"):
            path = "/" + path
        url = f"{self.base_url}{path}"
        if query:
            filtered = {k: v for k, v in query.items() if v is not None and v != ""}
            if filtered:
                url += "?" + urllib.parse.urlencode(filtered)

        data: bytes | None = None
        headers: dict[str, str] = {"Accept": "application/json"}
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = "application/json"
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"

        req = urllib.request.Request(url, data=data, headers=headers, method=method.upper())
        try:
            with self._opener.open(req, timeout=30) as resp:
                raw = resp.read()
                ctype = resp.headers.get("Content-Type", "")
                if "application/json" in ctype:
                    return json.loads(raw.decode("utf-8")) if raw else {}
                text = raw.decode("utf-8", errors="replace")
                try:
                    return json.loads(text)
                except json.JSONDecodeError:
                    return {"status": resp.status, "text": text}
        except urllib.error.HTTPError as exc:
            err_body = exc.read().decode("utf-8", errors="replace")
            if exc.code == 401 and auto_login and self.username and self.password:
                self.login(self.username, self.password)
                return self._raw_request(method, path, query=query, body=body, auto_login=False)
            try:
                parsed = json.loads(err_body)
            except json.JSONDecodeError:
                parsed = {"error": err_body or exc.reason}
            raise RuntimeError(f"HTTP {exc.code} {method} {path}: {json.dumps(parsed, ensure_ascii=False)}") from exc
        except urllib.error.URLError as exc:
            raise RuntimeError(f"Connection error for {url}: {exc.reason}") from exc

    def admin_request(
        self,
        method: str,
        subpath: str,
        query: dict[str, Any] | None = None,
        body: Any = None,
    ) -> Any:
        if not subpath.startswith("/"):
            subpath = "/" + subpath
        return self._raw_request(method, f"{self.api_prefix}{subpath}", query=query, body=body)


CLIENT = PanelClient()


def _tool(
    name: str,
    description: str,
    properties: dict[str, Any] | None = None,
    required: list[str] | None = None,
) -> dict[str, Any]:
    schema: dict[str, Any] = {
        "type": "object",
        "properties": properties or {},
    }
    if required:
        schema["required"] = required
    return {
        "name": name,
        "description": description,
        "inputSchema": schema,
    }


TOOLS: list[dict[str, Any]] = [
    # --- Connection & Auth ---
    _tool(
        "panel_configure",
        "Configure the target panel-probe server URL, admin prefix, Bearer/session token, or TLS verification.",
        {
            "base_url": {"type": "string", "description": "Base URL, e.g. http://127.0.0.1:8080"},
            "admin_prefix": {"type": "string", "description": "Admin prefix, default /admin"},
            "token": {"type": "string", "description": "Session or Bearer token"},
            "insecure": {"type": "boolean", "description": "Skip TLS certificate verification"},
        },
    ),
    _tool(
        "panel_login",
        "Authenticate with panel-probe using username and password (and optional TOTP code) and store the session token.",
        {
            "username": {"type": "string"},
            "password": {"type": "string"},
            "totp_code": {"type": "string", "description": "Optional 6-digit TOTP code"},
        },
        ["username", "password"],
    ),
    _tool("panel_site_info", "Fetch public site info (/api/site-info) without requiring authentication."),
    _tool("panel_overview", "Get admin dashboard overview: node counts, online status, users, traffic, and system stats."),
    _tool("panel_audit_logs", "List recent admin audit logs."),
    # --- Nodes ---
    _tool("list_nodes", "List all managed VPS nodes with their status, kernels, tags, and probe bindings."),
    _tool(
        "create_node",
        "Create a new node and generate its agent registration token.",
        {
            "name": {"type": "string"},
            "public_host": {"type": "string", "description": "Public IP or domain of the node"},
            "region_code": {"type": "string", "description": "2-letter region code, e.g. HK, US, JP"},
            "flag_emoji": {"type": "string"},
            "tags": {"type": "array", "items": {"type": "string"}},
            "billing_cycle": {"type": "string", "description": "monthly, quarterly, yearly, etc."},
            "price_cents": {"type": "integer"},
            "currency": {"type": "string"},
            "expires_at": {"type": "integer", "description": "Unix timestamp"},
            "traffic_reset_day": {"type": "integer"},
        },
        ["name", "public_host"],
    ),
    _tool(
        "update_node",
        "Update an existing node's metadata (name, host, region, tags, billing, etc.).",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "public_host": {"type": "string"},
            "region_code": {"type": "string"},
            "flag_emoji": {"type": "string"},
            "tags": {"type": "array", "items": {"type": "string"}},
            "billing_cycle": {"type": "string"},
            "price_cents": {"type": "integer"},
            "currency": {"type": "string"},
            "expires_at": {"type": "integer"},
            "traffic_reset_day": {"type": "integer"},
        },
        ["id", "name", "public_host"],
    ),
    _tool("delete_node", "Delete a node by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("sync_node", "Push the latest compiled config and rules to a node immediately.", {"id": {"type": "string"}}, ["id"]),
    _tool("rotate_node_token", "Rotate a node's agent authentication token.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "exec_node_op",
        "Execute a remote operation on an online node agent (e.g. restart_kernel, diagnose_forward, status).",
        {
            "id": {"type": "string"},
            "op": {"type": "string"},
            "params": {"type": "object", "description": "Optional JSON parameters for the op"},
        },
        ["id", "op"],
    ),
    _tool(
        "update_node_kernel",
        "Set desired kernel version and enabled state for a node (sing-box, xray, snell, mieru).",
        {
            "id": {"type": "string"},
            "kernel_type": {"type": "string", "description": "sing-box | xray | snell | mieru"},
            "desired_version": {"type": "string"},
            "enabled": {"type": "boolean"},
        },
        ["id", "kernel_type", "desired_version", "enabled"],
    ),
    _tool(
        "sync_probe_nodes",
        "Sync nodes from an external monitor-probe instance.",
        {
            "probe_url": {"type": "string"},
            "password": {"type": "string"},
            "auto_sync": {"type": "boolean"},
            "save_settings": {"type": "boolean"},
        },
    ),
    _tool("node_active_ips", "Get currently active client IPs connected to a node.", {"id": {"type": "string"}}, ["id"]),
    _tool("probe_node_services", "Trigger service latency probe on a node.", {"id": {"type": "string"}}, ["id"]),
    _tool("list_node_latency_logs", "List latency probe logs for a node.", {"id": {"type": "string"}}, ["id"]),
    # --- Inbounds, Outbounds & Certificates ---
    _tool("list_inbound_templates", "List built-in inbound protocol templates."),
    _tool(
        "list_inbounds",
        "List proxy inbounds, optionally filtered by node_id.",
        {"node_id": {"type": "string"}},
    ),
    _tool(
        "create_inbound",
        "Create a proxy inbound on a node and sync the node.",
        {
            "node_id": {"type": "string"},
            "tag": {"type": "string"},
            "kernel_type": {"type": "string", "description": "sing-box | xray | snell | mieru"},
            "protocol": {"type": "string", "description": "e.g. vless-reality, hysteria2, tuic, ss2022, trojan, vmess, snell"},
            "listen_port": {"type": "integer"},
            "settings": {"type": "object", "description": "Protocol-specific settings JSON"},
            "public_port": {"type": "integer"},
            "cert_id": {"type": "string"},
            "template_id": {"type": "string"},
            "override_json": {"type": "object"},
            "accounting_mode": {"type": "string", "description": "per_user | shared"},
            "traffic_multiplier": {"type": "number"},
            "enabled": {"type": "boolean"},
        },
        ["node_id", "tag", "kernel_type", "protocol", "listen_port", "settings"],
    ),
    _tool(
        "update_inbound",
        "Update an existing inbound by ID and sync the node.",
        {
            "id": {"type": "string"},
            "node_id": {"type": "string"},
            "tag": {"type": "string"},
            "kernel_type": {"type": "string"},
            "protocol": {"type": "string"},
            "listen_port": {"type": "integer"},
            "settings": {"type": "object"},
            "public_port": {"type": "integer"},
            "cert_id": {"type": "string"},
            "template_id": {"type": "string"},
            "override_json": {"type": "object"},
            "accounting_mode": {"type": "string"},
            "traffic_multiplier": {"type": "number"},
            "enabled": {"type": "boolean"},
        },
        ["id", "node_id", "tag", "kernel_type", "protocol", "listen_port", "settings"],
    ),
    _tool("delete_inbound", "Delete an inbound by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "batch_deploy_inbound",
        "Batch-deploy an inbound template across multiple nodes.",
        {
            "template_id": {"type": "string"},
            "node_ids": {"type": "array", "items": {"type": "string"}},
            "port_override": {"type": "integer"},
            "cert_id": {"type": "string"},
        },
        ["template_id", "node_ids"],
    ),
    _tool("list_outbounds", "List node outbounds, optionally filtered by node_id.", {"node_id": {"type": "string"}}),
    _tool(
        "upsert_outbound",
        "Create or update a node outbound and routing rules.",
        {
            "id": {"type": "string"},
            "node_id": {"type": "string"},
            "tag": {"type": "string"},
            "outbound_type": {"type": "string"},
            "settings": {"type": "object"},
            "routing_rules": {"type": "array", "items": {"type": "object"}},
            "enabled": {"type": "boolean"},
        },
        ["node_id", "tag", "outbound_type", "settings"],
    ),
    _tool("delete_outbound", "Delete an outbound by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("list_certificates", "List TLS certificates."),
    _tool(
        "upsert_certificate",
        "Create or update a TLS certificate (self_signed, custom, cloudflare, alidns, http01).",
        {
            "id": {"type": "string"},
            "domain": {"type": "string"},
            "provider": {"type": "string"},
            "credentials": {"type": "object"},
            "cert_pem": {"type": "string"},
            "key_pem": {"type": "string"},
            "auto_renew": {"type": "boolean"},
        },
        ["domain", "provider"],
    ),
    _tool("issue_certificate", "Issue or renew a certificate by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("delete_certificate", "Delete a certificate by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("gen_reality_keypair", "Generate an X25519 Reality keypair and short_id."),
    # --- Forwards & SNI Mux ---
    _tool("list_forwards", "List port forwarding rules, optionally filtered by node_id.", {"node_id": {"type": "string"}}),
    _tool(
        "upsert_forward",
        "Create or update a port forwarding rule.",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "node_id": {"type": "string"},
            "listen_port": {"type": "integer"},
            "target_host": {"type": "string"},
            "target_port": {"type": "integer"},
            "engine": {"type": "string", "description": "userspace | nftables | ..."},
            "protocol": {"type": "string", "description": "tcp+udp | tcp | udp"},
            "target_inbound_id": {"type": "string"},
            "tunnel_mode": {"type": "string", "description": "direct | tls | wss | ..."},
            "tunnel_opts": {"type": "object"},
            "sort_order": {"type": "integer"},
            "enabled": {"type": "boolean"},
        },
        ["name", "node_id", "listen_port", "target_host", "target_port"],
    ),
    _tool("delete_forward", "Delete a port forward rule by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("diagnose_forward", "Run connectivity diagnosis for a forward rule on its node.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "batch_import_forwards",
        "Batch import multiple forward rules.",
        {"items": {"type": "array", "items": {"type": "object"}}},
        ["items"],
    ),
    _tool("list_sni_mux", "List SNI multiplexer rules, optionally filtered by node_id.", {"node_id": {"type": "string"}}),
    _tool(
        "upsert_sni_mux",
        "Create or update an SNI mux rule.",
        {
            "id": {"type": "string"},
            "node_id": {"type": "string"},
            "sni_pattern": {"type": "string"},
            "target_port": {"type": "integer"},
            "listen_port": {"type": "integer"},
            "target_host": {"type": "string"},
            "is_default": {"type": "boolean"},
            "enabled": {"type": "boolean"},
        },
        ["node_id", "sni_pattern", "target_port"],
    ),
    _tool("delete_sni_mux", "Delete an SNI mux rule by ID.", {"id": {"type": "string"}}, ["id"]),
    # --- Users, Plans & Tags ---
    _tool("list_users", "List all users/members with quota, traffic usage, plan, and sub token."),
    _tool(
        "create_user",
        "Create a new member/user with unified proxy credentials and subscription token.",
        {
            "username": {"type": "string"},
            "password": {"type": "string"},
            "plan_id": {"type": "string"},
            "sub_enabled": {"type": "boolean"},
            "traffic_limit_bytes": {"type": "integer"},
            "expires_at": {"type": "integer"},
            "max_concurrent_ips": {"type": "integer"},
            "max_pull_ips": {"type": "integer"},
            "forward_limit_bytes": {"type": "integer"},
            "max_forward_rules": {"type": "integer"},
            "sub_group": {"type": "string"},
            "sub_tags": {"type": "array", "items": {"type": "string"}},
            "sub_alias": {"type": "string"},
            "speed_limit_mbps": {"type": "integer"},
            "notes": {"type": "string"},
        },
        ["username"],
    ),
    _tool(
        "update_user",
        "Update a user's plan, quota, expiry, status, or subscription settings.",
        {
            "id": {"type": "string"},
            "plan_id": {"type": "string"},
            "sub_enabled": {"type": "boolean"},
            "sub_open_until": {"type": "integer"},
            "traffic_limit_bytes": {"type": "integer"},
            "expires_at": {"type": "integer"},
            "max_concurrent_ips": {"type": "integer"},
            "status": {"type": "string", "description": "active | disabled"},
            "notes": {"type": "string"},
            "sub_alias": {"type": "string"},
            "speed_limit_mbps": {"type": "integer"},
        },
        ["id"],
    ),
    _tool("delete_user", "Delete a user by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "batch_users_action",
        "Perform a batch action on multiple users (enable, disable, renew_days, reset_traffic, set_group, set_tags).",
        {
            "user_ids": {"type": "array", "items": {"type": "string"}},
            "action": {"type": "string"},
            "value": {},
        },
        ["user_ids", "action"],
    ),
    _tool("reset_user_creds", "Reset a user's proxy UUID/password and subscription token.", {"id": {"type": "string"}}, ["id"]),
    _tool("reset_user_traffic", "Reset a user's consumed traffic counters to zero.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "open_timed_sub",
        "Temporarily open a user's subscription for N minutes.",
        {"id": {"type": "string"}, "minutes": {"type": "integer"}},
        ["id"],
    ),
    _tool("user_active_ips", "List active client IPs for a user.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "kick_user_ip",
        "Kick/disconnect an active IP for a user.",
        {"id": {"type": "string"}, "ip": {"type": "string"}},
        ["id", "ip"],
    ),
    _tool("list_plans", "List all subscription plans."),
    _tool(
        "upsert_plan",
        "Create or update a subscription plan.",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "traffic_limit_bytes": {"type": "integer"},
            "reset_day": {"type": "integer"},
            "max_concurrent_ips": {"type": "integer"},
            "allowed_tags": {"type": "array", "items": {"type": "string"}},
            "allowed_inbound_ids": {"type": "array", "items": {"type": "string"}},
            "default_template_id": {"type": "string"},
        },
        ["name", "traffic_limit_bytes"],
    ),
    _tool("delete_plan", "Delete a plan by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("list_tags", "List all node/user tags."),
    _tool(
        "upsert_tag",
        "Create or rename a tag.",
        {"id": {"type": "string"}, "name": {"type": "string"}},
        ["name"],
    ),
    _tool("delete_tag", "Delete a tag by ID.", {"id": {"type": "string"}}, ["id"]),
    # --- Subscriptions, External Sources & Rules ---
    _tool("list_external_sources", "List external subscription sources."),
    _tool(
        "upsert_external_source",
        "Create or update an external subscription source (subscription_url or manual_links).",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "source_type": {"type": "string", "description": "subscription_url | manual_links"},
            "source_url": {"type": "string"},
            "manual_content": {"type": "string"},
            "update_interval_min": {"type": "integer"},
            "name_prefix": {"type": "string"},
            "include_regex": {"type": "string"},
            "exclude_regex": {"type": "string"},
            "enabled": {"type": "boolean"},
        },
        ["name", "source_type"],
    ),
    _tool("sync_external_source", "Fetch and parse nodes from an external source now.", {"id": {"type": "string"}}, ["id"]),
    _tool("delete_external_source", "Delete an external source by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("list_rule_providers", "List locally hosted rule providers."),
    _tool(
        "upsert_rule_provider",
        "Create or update a rule provider.",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "upstream_url": {"type": "string"},
            "format": {"type": "string", "description": "yaml | text | mrs"},
            "behavior": {"type": "string", "description": "classical | domain | ipcidr"},
            "use_gh_proxy": {"type": "boolean"},
        },
        ["name", "upstream_url"],
    ),
    _tool("sync_rule_provider", "Sync a rule provider from its upstream URL now.", {"id": {"type": "string"}}, ["id"]),
    _tool("delete_rule_provider", "Delete a rule provider by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool("list_sub_templates", "List subscription rendering templates."),
    _tool(
        "upsert_sub_template",
        "Create or update a subscription template.",
        {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "target_client": {"type": "string", "description": "clash | singbox | v2ray | ..."},
            "template_body": {"type": "string"},
            "proxy_groups": {},
            "rename_rules": {},
            "is_default": {"type": "boolean"},
        },
        ["name", "target_client", "template_body", "proxy_groups"],
    ),
    _tool("delete_sub_template", "Delete a subscription template by ID.", {"id": {"type": "string"}}, ["id"]),
    _tool(
        "preview_subscription",
        "Render and preview a user's subscription output for a target client.",
        {"user_id": {"type": "string"}, "client": {"type": "string"}},
        ["user_id", "client"],
    ),
    _tool("list_sub_pull_logs", "List subscription pull logs, optionally filtered by user_id.", {"user_id": {"type": "string"}}),
    # --- Settings, Backup & Generic Escape Hatch ---
    _tool("get_settings", "Get all panel settings."),
    _tool(
        "put_settings",
        "Update panel settings (pass a JSON object of key/value pairs).",
        {"settings": {"type": "object"}},
        ["settings"],
    ),
    _tool("test_notify", "Send a test notification via configured notifier."),
    _tool(
        "export_json_backup",
        "Export a full JSON backup of panel-probe configuration.",
        {"include_secrets": {"type": "boolean"}},
    ),
    _tool(
        "api_request",
        "Raw escape-hatch to call any panel-probe admin API endpoint (relative to admin API prefix) or public path (if path starts with /api/ or /s/).",
        {
            "method": {"type": "string", "description": "GET | POST | PUT | DELETE"},
            "path": {"type": "string", "description": "e.g. /federation or /probe/settings or /api/portal/<token>"},
            "query": {"type": "object"},
            "body": {},
        },
        ["method", "path"],
    ),
]


def handle_tool_call(name: str, args: dict[str, Any]) -> Any:
    c = CLIENT
    if name == "panel_configure":
        return c.configure(
            base_url=args.get("base_url"),
            admin_prefix=args.get("admin_prefix"),
            token=args.get("token"),
            insecure=args.get("insecure"),
        )
    if name == "panel_login":
        return c.login(args["username"], args["password"], args.get("totp_code", ""))
    if name == "panel_site_info":
        return c._raw_request("GET", "/api/site-info", auto_login=False)
    if name == "panel_overview":
        return c.admin_request("GET", "/overview")
    if name == "panel_audit_logs":
        return c.admin_request("GET", "/audit-logs")

    # Nodes
    if name == "list_nodes":
        return c.admin_request("GET", "/nodes")
    if name == "create_node":
        return c.admin_request("POST", "/nodes", body=args)
    if name == "update_node":
        nid = args["id"]
        body = {k: v for k, v in args.items() if k != "id"}
        return c.admin_request("PUT", f"/nodes/{nid}", body=body)
    if name == "delete_node":
        return c.admin_request("DELETE", f"/nodes/{args['id']}")
    if name == "sync_node":
        return c.admin_request("POST", f"/nodes/{args['id']}/sync")
    if name == "rotate_node_token":
        return c.admin_request("POST", f"/nodes/{args['id']}/rotate-token")
    if name == "exec_node_op":
        return c.admin_request(
            "POST",
            f"/nodes/{args['id']}/op",
            body={"op": args["op"], "params": args.get("params", {})},
        )
    if name == "update_node_kernel":
        return c.admin_request(
            "PUT",
            f"/nodes/{args['id']}/kernels",
            body={
                "kernel_type": args["kernel_type"],
                "desired_version": args["desired_version"],
                "enabled": args["enabled"],
            },
        )
    if name == "sync_probe_nodes":
        return c.admin_request("POST", "/nodes/sync-probe", body=args)
    if name == "node_active_ips":
        return c.admin_request("GET", f"/nodes/{args['id']}/active-ips")
    if name == "probe_node_services":
        return c.admin_request("POST", f"/nodes/{args['id']}/probe-services")
    if name == "list_node_latency_logs":
        return c.admin_request("GET", f"/nodes/{args['id']}/latency-logs")

    # Inbounds, Outbounds & Certs
    if name == "list_inbound_templates":
        return c.admin_request("GET", "/inbound-templates")
    if name == "list_inbounds":
        return c.admin_request("GET", "/inbounds", query={"node_id": args.get("node_id")})
    if name == "create_inbound":
        return c.admin_request("POST", "/inbounds", body=args)
    if name == "update_inbound":
        iid = args["id"]
        body = {k: v for k, v in args.items() if k != "id"}
        return c.admin_request("PUT", f"/inbounds/{iid}", body=body)
    if name == "delete_inbound":
        return c.admin_request("DELETE", f"/inbounds/{args['id']}")
    if name == "batch_deploy_inbound":
        return c.admin_request("POST", "/inbounds/batch-deploy", body=args)
    if name == "list_outbounds":
        return c.admin_request("GET", "/outbounds", query={"node_id": args.get("node_id")})
    if name == "upsert_outbound":
        return c.admin_request("POST", "/outbounds", body=args)
    if name == "delete_outbound":
        return c.admin_request("DELETE", f"/outbounds/{args['id']}")
    if name == "list_certificates":
        return c.admin_request("GET", "/certificates")
    if name == "upsert_certificate":
        return c.admin_request("POST", "/certificates", body=args)
    if name == "issue_certificate":
        return c.admin_request("POST", f"/certificates/{args['id']}/issue")
    if name == "delete_certificate":
        return c.admin_request("DELETE", f"/certificates/{args['id']}")
    if name == "gen_reality_keypair":
        return c.admin_request("POST", "/tools/reality-keypair")

    # Forwards & SNI Mux
    if name == "list_forwards":
        return c.admin_request("GET", "/forwards", query={"node_id": args.get("node_id")})
    if name == "upsert_forward":
        return c.admin_request("POST", "/forwards", body=args)
    if name == "delete_forward":
        return c.admin_request("DELETE", f"/forwards/{args['id']}")
    if name == "diagnose_forward":
        return c.admin_request("POST", f"/forwards/{args['id']}/diagnose")
    if name == "batch_import_forwards":
        return c.admin_request("POST", "/forwards/batch-import", body=args)
    if name == "list_sni_mux":
        return c.admin_request("GET", "/sni-mux", query={"node_id": args.get("node_id")})
    if name == "upsert_sni_mux":
        return c.admin_request("POST", "/sni-mux", body=args)
    if name == "delete_sni_mux":
        return c.admin_request("DELETE", f"/sni-mux/{args['id']}")

    # Users, Plans & Tags
    if name == "list_users":
        return c.admin_request("GET", "/users")
    if name == "create_user":
        return c.admin_request("POST", "/users", body=args)
    if name == "update_user":
        uid = args["id"]
        body = {k: v for k, v in args.items() if k != "id"}
        return c.admin_request("PUT", f"/users/{uid}", body=body)
    if name == "delete_user":
        return c.admin_request("DELETE", f"/users/{args['id']}")
    if name == "batch_users_action":
        return c.admin_request("POST", "/users/batch", body=args)
    if name == "reset_user_creds":
        return c.admin_request("POST", f"/users/{args['id']}/reset-creds")
    if name == "reset_user_traffic":
        return c.admin_request("POST", f"/users/{args['id']}/reset-traffic")
    if name == "open_timed_sub":
        body = {"minutes": args["minutes"]} if "minutes" in args else {}
        return c.admin_request("POST", f"/users/{args['id']}/timed-sub", body=body)
    if name == "user_active_ips":
        return c.admin_request("GET", f"/users/{args['id']}/active-ips")
    if name == "kick_user_ip":
        return c.admin_request("POST", f"/users/{args['id']}/kick-ip", body={"ip": args["ip"]})
    if name == "list_plans":
        return c.admin_request("GET", "/plans")
    if name == "upsert_plan":
        return c.admin_request("POST", "/plans", body=args)
    if name == "delete_plan":
        return c.admin_request("DELETE", f"/plans/{args['id']}")
    if name == "list_tags":
        return c.admin_request("GET", "/tags")
    if name == "upsert_tag":
        return c.admin_request("POST", "/tags", body=args)
    if name == "delete_tag":
        return c.admin_request("DELETE", f"/tags/{args['id']}")

    # Subscriptions, External Sources & Rules
    if name == "list_external_sources":
        return c.admin_request("GET", "/external-sources")
    if name == "upsert_external_source":
        return c.admin_request("POST", "/external-sources", body=args)
    if name == "sync_external_source":
        return c.admin_request("POST", f"/external-sources/{args['id']}/sync")
    if name == "delete_external_source":
        return c.admin_request("DELETE", f"/external-sources/{args['id']}")
    if name == "list_rule_providers":
        return c.admin_request("GET", "/rule-providers")
    if name == "upsert_rule_provider":
        return c.admin_request("POST", "/rule-providers", body=args)
    if name == "sync_rule_provider":
        return c.admin_request("POST", f"/rule-providers/{args['id']}/sync")
    if name == "delete_rule_provider":
        return c.admin_request("DELETE", f"/rule-providers/{args['id']}")
    if name == "list_sub_templates":
        return c.admin_request("GET", "/sub-templates")
    if name == "upsert_sub_template":
        return c.admin_request("POST", "/sub-templates", body=args)
    if name == "delete_sub_template":
        return c.admin_request("DELETE", f"/sub-templates/{args['id']}")
    if name == "preview_subscription":
        return c.admin_request(
            "GET",
            "/subscriptions/preview",
            query={"user_id": args["user_id"], "client": args["client"]},
        )
    if name == "list_sub_pull_logs":
        return c.admin_request("GET", "/sub-pull-logs", query={"user_id": args.get("user_id")})

    # Settings, Backup & Escape Hatch
    if name == "get_settings":
        return c.admin_request("GET", "/settings")
    if name == "put_settings":
        return c.admin_request("PUT", "/settings", body=args["settings"])
    if name == "test_notify":
        return c.admin_request("POST", "/notify/test")
    if name == "export_json_backup":
        inc = "true" if args.get("include_secrets") else "false"
        return c.admin_request("GET", "/backup/json", query={"include_secrets": inc})
    if name == "api_request":
        path = args["path"]
        method = args["method"].upper()
        query = args.get("query")
        body = args.get("body")
        if path.startswith("/api/") or path.startswith("/s/"):
            return c._raw_request(method, path, query=query, body=body)
        return c.admin_request(method, path, query=query, body=body)

    raise ValueError(f"Unknown tool: {name}")


def _write_msg(msg: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(msg, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def _error_resp(req_id: Any, code: int, message: str) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": message}}


def handle_message(msg: dict[str, Any]) -> dict[str, Any] | None:
    method = msg.get("method")
    req_id = msg.get("id")
    params = msg.get("params") or {}

    if method == "notifications/initialized" or req_id is None:
        return None

    if method == "initialize":
        return {
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": SERVER_INFO,
            },
        }

    if method == "ping":
        return {"jsonrpc": "2.0", "id": req_id, "result": {}}

    if method == "tools/list":
        return {"jsonrpc": "2.0", "id": req_id, "result": {"tools": TOOLS}}

    if method == "tools/call":
        tool_name = params.get("name", "")
        arguments = params.get("arguments") or {}
        try:
            result = handle_tool_call(tool_name, arguments)
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [
                        {
                            "type": "text",
                            "text": json.dumps(result, ensure_ascii=False, indent=2),
                        }
                    ],
                    "isError": False,
                },
            }
        except Exception as exc:
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [{"type": "text", "text": str(exc)}],
                    "isError": True,
                },
            }

    return _error_resp(req_id, -32601, f"Method not found: {method}")


def run_stdio() -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError as exc:
            _write_msg(_error_resp(None, -32700, f"Parse error: {exc}"))
            continue
        resp = handle_message(msg)
        if resp is not None:
            _write_msg(resp)


def create_http_server(
    host: str,
    port: int,
    mcp_path: str,
    auth_token: str,
    allow_unauthenticated: bool = False,
) -> http.server.ThreadingHTTPServer:
    if not auth_token and not allow_unauthenticated:
        raise ValueError(
            "MCP_AUTH_TOKEN (or --auth-token) is required in HTTP mode. "
            "Pass --allow-unauthenticated only behind a trusted authenticating proxy."
        )
    normalized_path = "/" + mcp_path.strip("/")

    class StreamableHTTPHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args: Any) -> None:
            sys.stderr.write(f"[panel-probe-mcp] {self.address_string()} - {format % args}\n")

        def _send_json(self, status: int, payload: Any, extra_headers: dict[str, str] | None = None) -> None:
            body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body)

        def _send_empty(self, status: int, extra_headers: dict[str, str] | None = None) -> None:
            self.send_response(status)
            self.send_header("Content-Length", "0")
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()

        def _check_auth(self) -> bool:
            if allow_unauthenticated and not auth_token:
                return True
            header = self.headers.get("Authorization", "")
            if not header.startswith("Bearer "):
                self._send_json(
                    401,
                    {"error": "unauthorized"},
                    {"WWW-Authenticate": 'Bearer realm="panel-probe-mcp"'},
                )
                return False
            provided = header[len("Bearer "):].strip()
            if not hmac.compare_digest(provided, auth_token):
                self._send_json(
                    401,
                    {"error": "invalid token"},
                    {"WWW-Authenticate": 'Bearer realm="panel-probe-mcp", error="invalid_token"'},
                )
                return False
            return True

        def do_GET(self) -> None:
            path = urllib.parse.urlsplit(self.path).path
            if path == "/healthz":
                self._send_json(200, {"ok": True, "server": SERVER_INFO})
                return
            if path == normalized_path:
                if not self._check_auth():
                    return
                self._send_json(405, {"error": "Method Not Allowed: use POST for JSON-RPC requests"})
                return
            self._send_json(404, {"error": "not found"})

        def do_DELETE(self) -> None:
            path = urllib.parse.urlsplit(self.path).path
            if path != normalized_path:
                self._send_json(404, {"error": "not found"})
                return
            if not self._check_auth():
                return
            self._send_empty(204)

        def do_POST(self) -> None:
            path = urllib.parse.urlsplit(self.path).path
            if path != normalized_path:
                self._send_json(404, {"error": "not found"})
                return
            if not self._check_auth():
                return
            try:
                length = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._send_json(400, _error_resp(None, -32600, "Invalid Content-Length"))
                return
            if length <= 0 or length > 10 * 1024 * 1024:
                self._send_json(400, _error_resp(None, -32600, "Invalid request body size"))
                return
            raw = self.rfile.read(length)
            try:
                payload = json.loads(raw.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                self._send_json(400, _error_resp(None, -32700, f"Parse error: {exc}"))
                return

            session_id = self.headers.get("Mcp-Session-Id") or str(uuid.uuid4())
            headers = {"Mcp-Session-Id": session_id}

            if isinstance(payload, list):
                responses = [r for item in payload if (r := handle_message(item)) is not None]
                if not responses:
                    self._send_empty(202, headers)
                else:
                    self._send_json(200, responses, headers)
                return

            if not isinstance(payload, dict):
                self._send_json(400, _error_resp(None, -32600, "Invalid Request"))
                return

            resp = handle_message(payload)
            if resp is None:
                self._send_empty(202, headers)
                return
            self._send_json(200, resp, headers)

    return http.server.ThreadingHTTPServer((host, port), StreamableHTTPHandler)


def main() -> None:
    parser = argparse.ArgumentParser(description="panel-probe MCP Server")
    parser.add_argument(
        "--http",
        action="store_true",
        help="Run as Streamable HTTP MCP server instead of stdio",
    )
    parser.add_argument("--host", default=os.environ.get("MCP_HOST", "0.0.0.0"))
    parser.add_argument("--port", type=int, default=int(os.environ.get("MCP_PORT", "8090")))
    parser.add_argument("--path", default=os.environ.get("MCP_PATH", "/mcp"))
    parser.add_argument("--auth-token", default=os.environ.get("MCP_AUTH_TOKEN", ""))
    parser.add_argument(
        "--allow-unauthenticated",
        action="store_true",
        help="Allow HTTP mode without MCP_AUTH_TOKEN (only use behind an authenticating reverse proxy)",
    )
    args = parser.parse_args()

    use_http = args.http or os.environ.get("MCP_TRANSPORT", "").lower() == "http"
    if not use_http:
        run_stdio()
        return

    server = create_http_server(
        host=args.host,
        port=args.port,
        mcp_path=args.path,
        auth_token=args.auth_token.strip(),
        allow_unauthenticated=args.allow_unauthenticated,
    )
    sys.stderr.write(
        f"[panel-probe-mcp] Streamable HTTP listening on http://{args.host}:{args.port}/"
        f"{args.path.strip('/')} (auth={'disabled' if args.allow_unauthenticated and not args.auth_token else 'bearer'})\n"
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
