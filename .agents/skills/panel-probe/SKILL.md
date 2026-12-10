---
name: panel-probe
description: >-
  Operate and manage panel-probe instances: nodes, multi-kernel proxy inbounds/outbounds,
  port forwards, SNI mux, TLS certificates, carpool users/plans/tags, subscriptions,
  rule providers, and backups. Use when the user asks to manage, configure, diagnose,
  or operate panel-probe via MCP tools, REST API, or local server commands.
---

# Panel-Probe Operations

Use the `panel-probe` MCP server tools (preferred) or `curl` against the admin API (`/api/admin` by default, or `{admin_prefix}/api`).

## 1. Connect & Authenticate

1. If targeting a non-default server or custom admin prefix, call `panel_configure` with `base_url`, `admin_prefix`, and optionally `insecure: true` for self-signed TLS.
2. Call `panel_login` with `username`, `password` (and `totp_code` if 2FA is enabled).
3. Verify connectivity with `panel_overview` or `panel_site_info`.

## 2. Core Workflows

### Onboard a VPS Node
1. Call `create_node` (`name`, `public_host`, optional `region_code`, `tags`). Save the returned `id` and `agent_token`.
2. Provide the install command to the user:
   `curl -fsSL <BASE_URL>/install-agent.sh | sudo bash -s -- --server <BASE_URL> --token <AGENT_TOKEN>`
3. After the agent connects, check `list_nodes` and configure kernels with `update_node_kernel` (`sing-box`, `xray`, `snell`, `mieru`).

### Deploy Proxy Inbounds & Certificates
1. For TLS protocols (`hysteria2`, `tuic`, `trojan`), create/issue a cert via `upsert_certificate` + `issue_certificate` first.
2. For `vless-reality`, call `gen_reality_keypair` or omit `private_key` in `create_inbound` (auto-generated).
3. Call `create_inbound` (single node) or `batch_deploy_inbound` (template across multiple `node_ids`). Changes auto-sync to online nodes; use `sync_node` to force sync.

### Port Forwarding & SNI Mux
1. Create/update forwards with `upsert_forward` (`name`, `node_id`, `listen_port`, `target_host`, `target_port`, `engine`, `protocol`, `tunnel_mode`).
2. Verify connectivity with `diagnose_forward`.
3. Configure port-443 SNI multiplexing with `upsert_sni_mux`.

### Carpool Users, Plans & Subscriptions
1. Organize access with `upsert_tag` and `upsert_plan` (`traffic_limit_bytes`, `allowed_tags`, `allowed_inbound_ids`).
2. Create members with `create_user` (returns `id` and `sub_token`; subscription URL is `<BASE_URL>/s/<sub_token>`).
3. Manage lifecycle: `update_user`, `batch_users_action`, `open_timed_sub`, `reset_user_traffic`, `reset_user_creds`, `user_active_ips`, `kick_user_ip`.
4. Mix external sources (`upsert_external_source` + `sync_external_source`), rule providers (`upsert_rule_provider` + `sync_rule_provider`), and templates (`upsert_sub_template`), then verify with `preview_subscription`.

### Settings, Diagnostics & Backup
- Inspect/update panel settings: `get_settings` / `put_settings`.
- Inspect audit trail: `panel_audit_logs`; subscription pulls: `list_sub_pull_logs`.
- Export config backup: `export_json_backup`.
- For endpoints without a dedicated tool (e.g. federation, probe themes, user sub-config), use `api_request`.

## References

- Detailed API endpoints, request fields, and local dev commands: [references/api-reference.md](./references/api-reference.md)
