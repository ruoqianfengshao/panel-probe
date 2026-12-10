# Panel-Probe API & CLI Reference

## Local Development Server

```bash
# Build frontend
cd web && pnpm install && pnpm build && cd ..

# Run panel-server
PANEL_MASTER_KEY="dev-secret-key" PANEL_ADMIN_PASS="admin12345" cargo run -p panel-server
```

## Authentication

- Login endpoint: `POST /api/admin/auth/login` with `{"username": "...", "password": "...", "totp_code": ""}`
- Sets `pp_session` HttpOnly cookie; all admin endpoints also accept `Authorization: Bearer <token>`.
- Custom `admin_prefix` (other than `/admin`) mounts admin API at `{admin_prefix}/api`.

## Admin API Endpoints Summary

| Domain | Method & Path | MCP Tool |
| :--- | :--- | :--- |
| Auth & Overview | `POST /auth/login`, `GET /overview`, `GET /audit-logs` | `panel_login`, `panel_overview`, `panel_audit_logs` |
| Nodes | `GET/POST /nodes`, `PUT/DELETE /nodes/{id}`, `POST /nodes/{id}/sync`, `POST /nodes/{id}/rotate-token`, `POST /nodes/{id}/op`, `PUT /nodes/{id}/kernels`, `POST /nodes/sync-probe`, `GET /nodes/{id}/active-ips`, `POST /nodes/{id}/probe-services`, `GET /nodes/{id}/latency-logs` | `list_nodes`, `create_node`, `update_node`, `delete_node`, `sync_node`, `rotate_node_token`, `exec_node_op`, `update_node_kernel`, `sync_probe_nodes`, `node_active_ips`, `probe_node_services`, `list_node_latency_logs` |
| Inbounds & Outbounds | `GET /inbound-templates`, `GET/POST /inbounds`, `PUT/DELETE /inbounds/{id}`, `POST /inbounds/batch-deploy`, `GET/POST /outbounds`, `DELETE /outbounds/{id}` | `list_inbound_templates`, `list_inbounds`, `create_inbound`, `update_inbound`, `delete_inbound`, `batch_deploy_inbound`, `list_outbounds`, `upsert_outbound`, `delete_outbound` |
| Certificates & Tools | `GET/POST /certificates`, `POST /certificates/{id}/issue`, `DELETE /certificates/{id}`, `POST /tools/reality-keypair` | `list_certificates`, `upsert_certificate`, `issue_certificate`, `delete_certificate`, `gen_reality_keypair` |
| Forwards & SNI Mux | `GET/POST /forwards`, `DELETE /forwards/{id}`, `POST /forwards/{id}/diagnose`, `POST /forwards/batch-import`, `GET/POST /sni-mux`, `DELETE /sni-mux/{id}` | `list_forwards`, `upsert_forward`, `delete_forward`, `diagnose_forward`, `batch_import_forwards`, `list_sni_mux`, `upsert_sni_mux`, `delete_sni_mux` |
| Users, Plans & Tags | `GET/POST /users`, `PUT/DELETE /users/{id}`, `POST /users/batch`, `POST /users/{id}/reset-creds`, `POST /users/{id}/reset-traffic`, `POST /users/{id}/timed-sub`, `GET /users/{id}/active-ips`, `POST /users/{id}/kick-ip`, `GET/POST /plans`, `DELETE /plans/{id}`, `GET/POST /tags`, `DELETE /tags/{id}` | `list_users`, `create_user`, `update_user`, `delete_user`, `batch_users_action`, `reset_user_creds`, `reset_user_traffic`, `open_timed_sub`, `user_active_ips`, `kick_user_ip`, `list_plans`, `upsert_plan`, `delete_plan`, `list_tags`, `upsert_tag`, `delete_tag` |
| Subscriptions & Rules | `GET/POST /external-sources`, `POST /external-sources/{id}/sync`, `DELETE /external-sources/{id}`, `GET/POST /rule-providers`, `POST /rule-providers/{id}/sync`, `DELETE /rule-providers/{id}`, `GET/POST /sub-templates`, `DELETE /sub-templates/{id}`, `GET /subscriptions/preview`, `GET /sub-pull-logs` | `list_external_sources`, `upsert_external_source`, `sync_external_source`, `delete_external_source`, `list_rule_providers`, `upsert_rule_provider`, `sync_rule_provider`, `delete_rule_provider`, `list_sub_templates`, `upsert_sub_template`, `delete_sub_template`, `preview_subscription`, `list_sub_pull_logs` |
| Settings & Backup | `GET/PUT /settings`, `POST /notify/test`, `GET /backup/json` | `get_settings`, `put_settings`, `test_notify`, `export_json_backup` |
| Other Endpoints | `/federation`, `/probe/settings`, `/probe/themes`, `/users/{id}/sub-config`, `/api/portal/{token}`, `/s/{token}` | `api_request` |
