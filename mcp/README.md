# panel-probe MCP Server

Zero-dependency Python 3 MCP server for `panel-probe`, supporting both:
- **Stdio** mode (default, for local MCP clients)
- **Streamable HTTP** mode (`--http`, for remote server deployment with mandatory Bearer Token authentication)

## 1. Server Deployment (Streamable HTTP + Bearer Auth)

When deployed on a server, HTTP mode **requires** `MCP_AUTH_TOKEN` (or `--auth-token`) and rejects unauthenticated requests with `401 Unauthorized` (using constant-time `hmac.compare_digest` verification).

```bash
export MCP_AUTH_TOKEN="$(openssl rand -hex 32)"
export PANEL_PROBE_URL="http://127.0.0.1:8080"
export PANEL_PROBE_ADMIN_PREFIX="/admin"
export PANEL_PROBE_USERNAME="admin"
export PANEL_PROBE_PASSWORD="your-admin-password"

python3 /opt/panel-probe/mcp/panel_probe_mcp.py --http --host 127.0.0.1 --port 8090
```

- MCP endpoint: `POST http://127.0.0.1:8090/mcp` (requires `Authorization: Bearer <MCP_AUTH_TOKEN>`)
- Health check: `GET http://127.0.0.1:8090/healthz`

Put Caddy/Nginx with HTTPS in front of `127.0.0.1:8090` so the Bearer token is encrypted in transit:

```caddyfile
mcp.example.com {
    reverse_proxy /mcp 127.0.0.1:8090
    reverse_proxy /healthz 127.0.0.1:8090
}
```

### Connecting from MCP Clients

If your MCP client supports `headers` on Streamable HTTP:
```json
{
  "mcpServers": {
    "panel-probe": {
      "url": "https://mcp.example.com/mcp",
      "headers": {
        "Authorization": "Bearer <MCP_AUTH_TOKEN>"
      }
    }
  }
}
```

Or via `mcp-remote` stdio bridge:
```json
{
  "mcpServers": {
    "panel-probe": {
      "command": "npx",
      "args": [
        "-y",
        "mcp-remote",
        "https://mcp.example.com/mcp",
        "--header",
        "Authorization: Bearer <MCP_AUTH_TOKEN>"
      ]
    }
  }
}
```

## 2. Local Stdio Mode

```bash
python3 /Users/vico/workspace/vico/panel-probe/mcp/panel_probe_mcp.py
```

## 3. Running Tests

```bash
python3 /Users/vico/workspace/vico/panel-probe/mcp/test_mcp.py
```
