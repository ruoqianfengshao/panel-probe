use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};

use super::models::{
    CertificateSecret, CertificateView, ForwardRuleRow, InboundRow, InboundTemplateRow,
    NodeOutboundRow, TunnelRow,
};
use super::Db;

fn map_inbound(r: &Row) -> rusqlite::Result<InboundRow> {
    let settings_str: String = r.get(9)?;
    let override_str: String = r.get(10)?;
    Ok(InboundRow {
        id: r.get(0)?,
        node_id: r.get(1)?,
        template_id: r.get(2)?,
        tag: r.get(3)?,
        kernel_type: r.get(4)?,
        protocol: r.get(5)?,
        listen_port: r.get(6)?,
        public_port: r.get(7)?,
        cert_id: r.get(8)?,
        settings: serde_json::from_str(&settings_str).unwrap_or_else(|_| serde_json::json!({})),
        override_json: serde_json::from_str(&override_str)
            .unwrap_or_else(|_| serde_json::json!({})),
        accounting_mode: r.get(11)?,
        traffic_multiplier: r.get(12)?,
        enabled: r.get::<_, i64>(13)? != 0,
        hide_direct_in_sub: r.get::<_, i64>(14)? != 0,
        created_at: r.get(15)?,
    })
}

fn map_forward(r: &Row) -> rusqlite::Result<ForwardRuleRow> {
    let opts_str: String = r.get(11)?;
    Ok(ForwardRuleRow {
        id: r.get(0)?,
        name: r.get(1)?,
        node_id: r.get(2)?,
        owner_user_id: r.get(3)?,
        tunnel_id: r.get(17)?,
        exit_port: r.get(18)?,
        engine: r.get(4)?,
        protocol: r.get(5)?,
        listen_port: r.get(6)?,
        target_host: r.get(7)?,
        target_port: r.get(8)?,
        target_inbound_id: r.get(9)?,
        tunnel_mode: r.get(10)?,
        tunnel_opts: serde_json::from_str(&opts_str).unwrap_or_else(|_| serde_json::json!({})),
        sort_order: r.get(12)?,
        up_bytes: r.get(13)?,
        down_bytes: r.get(14)?,
        enabled: r.get::<_, i64>(15)? != 0,
        created_at: r.get(16)?,
    })
}

fn map_tunnel(r: &Row) -> rusqlite::Result<TunnelRow> {
    let blocked_str: String = r.get(14)?;
    Ok(TunnelRow {
        id: r.get(0)?,
        name: r.get(1)?,
        tunnel_type: r.get(2)?,
        entry_node_ids: Vec::new(),
        exit_node_ids: Vec::new(),
        protocol: r.get(3)?,
        engine: r.get(4)?,
        cert_id: r.get(5)?,
        sni: r.get(6)?,
        ws_path: r.get(7)?,
        insecure_skip_verify: r.get::<_, i64>(8)? != 0,
        proxy_protocol: r.get::<_, i64>(9)? != 0,
        traffic_multiplier: r.get(10)?,
        billing_mode: r.get(11)?,
        port_range_start: r.get(12)?,
        port_range_end: r.get(13)?,
        blocked_ports: serde_json::from_str(&blocked_str).unwrap_or_default(),
        default_speed_limit_mbps: r.get(15)?,
        is_public: r.get::<_, i64>(16)? != 0,
        allowed_user_ids: Vec::new(),
        enabled: r.get::<_, i64>(17)? != 0,
        created_at: r.get(18)?,
    })
}

fn hydrate_tunnel_relations(conn: &rusqlite::Connection, tunnels: &mut [TunnelRow]) -> rusqlite::Result<()> {
    if tunnels.is_empty() {
        return Ok(());
    }
    let mut node_stmt = conn.prepare(
        "SELECT tunnel_id, node_id, role FROM tunnel_nodes ORDER BY sort_order ASC, node_id ASC",
    )?;
    let mut entry_map: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let mut exit_map: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let node_rows = node_stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in node_rows {
        let (tid, nid, role) = row?;
        if role == "exit" {
            exit_map.entry(tid).or_default().push(nid);
        } else {
            entry_map.entry(tid).or_default().push(nid);
        }
    }

    let mut user_stmt = conn.prepare(
        "SELECT tunnel_id, user_id FROM user_tunnels ORDER BY created_at ASC",
    )?;
    let mut user_map: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let user_rows = user_stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in user_rows {
        let (tid, uid) = row?;
        user_map.entry(tid).or_default().push(uid);
    }

    for t in tunnels.iter_mut() {
        if let Some(v) = entry_map.remove(&t.id) {
            t.entry_node_ids = v;
        }
        if let Some(v) = exit_map.remove(&t.id) {
            t.exit_node_ids = v;
        }
        if let Some(v) = user_map.remove(&t.id) {
            t.allowed_user_ids = v;
        }
    }
    Ok(())
}

impl Db {
    pub async fn list_certificates(&self) -> Result<Vec<CertificateView>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, domain, provider, cert_pem, expires_at, auto_renew, last_error, updated_at
                 FROM certificates ORDER BY domain ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                let pem: String = r.get(3)?;
                Ok(CertificateView {
                    id: r.get(0)?,
                    domain: r.get(1)?,
                    provider: r.get(2)?,
                    has_cert: !pem.trim().is_empty(),
                    expires_at: r.get(4)?,
                    auto_renew: r.get::<_, i64>(5)? != 0,
                    last_error: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_certificate_secret(&self, id: &str) -> Result<Option<CertificateSecret>> {
        let id = id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, domain, provider, credentials_enc, cert_pem, key_pem_enc, expires_at, auto_renew
                 FROM certificates WHERE id = ?1",
                params![id],
                |r| {
                    Ok(CertificateSecret {
                        id: r.get(0)?,
                        domain: r.get(1)?,
                        provider: r.get(2)?,
                        credentials_enc: r.get(3)?,
                        cert_pem: r.get(4)?,
                        key_pem_enc: r.get(5)?,
                        expires_at: r.get(6)?,
                        auto_renew: r.get::<_, i64>(7)? != 0,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn list_due_acme_certificates(&self, renew_before_ts: i64) -> Result<Vec<CertificateSecret>> {
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, domain, provider, credentials_enc, cert_pem, key_pem_enc, expires_at, auto_renew
                 FROM certificates
                 WHERE auto_renew = 1 AND provider IN ('cloudflare', 'alidns')
                   AND (expires_at IS NULL OR expires_at < ?1 OR cert_pem = '')",
            )?;
            let rows = stmt.query_map(params![renew_before_ts], |r| {
                Ok(CertificateSecret {
                    id: r.get(0)?,
                    domain: r.get(1)?,
                    provider: r.get(2)?,
                    credentials_enc: r.get(3)?,
                    cert_pem: r.get(4)?,
                    key_pem_enc: r.get(5)?,
                    expires_at: r.get(6)?,
                    auto_renew: r.get::<_, i64>(7)? != 0,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_certificate(
        &self,
        id: String,
        domain: String,
        provider: String,
        credentials_enc: Option<Vec<u8>>,
        cert_pem: String,
        key_pem_enc: Option<Vec<u8>>,
        expires_at: Option<i64>,
        auto_renew: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO certificates (id, domain, provider, credentials_enc, cert_pem, key_pem_enc, expires_at, auto_renew, last_error, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   domain = excluded.domain,
                   provider = excluded.provider,
                   credentials_enc = COALESCE(excluded.credentials_enc, certificates.credentials_enc),
                   cert_pem = CASE WHEN excluded.cert_pem != '' THEN excluded.cert_pem ELSE certificates.cert_pem END,
                   key_pem_enc = COALESCE(excluded.key_pem_enc, certificates.key_pem_enc),
                   expires_at = COALESCE(excluded.expires_at, certificates.expires_at),
                   auto_renew = excluded.auto_renew,
                   last_error = '',
                   updated_at = excluded.updated_at",
                params![id, domain, provider, credentials_enc, cert_pem, key_pem_enc, expires_at, auto_renew as i64, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_certificate_material(
        &self,
        id: &str,
        cert_pem: &str,
        key_pem_enc: Vec<u8>,
        expires_at: i64,
    ) -> Result<()> {
        let id = id.to_string();
        let cert_pem = cert_pem.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "UPDATE certificates SET cert_pem=?2, key_pem_enc=?3, expires_at=?4, last_error='', updated_at=?5 WHERE id=?1",
                params![id, cert_pem, key_pem_enc, expires_at, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn set_certificate_error(&self, id: &str, err: &str) -> Result<()> {
        let id = id.to_string();
        let err = err.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "UPDATE certificates SET last_error=?2, updated_at=?3 WHERE id=?1",
                params![id, err, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_certificate(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM certificates WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_inbound_templates(&self) -> Result<Vec<InboundTemplateRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, kernel_type, protocol, default_port, settings_json, created_at
                 FROM inbound_templates ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                let s: String = r.get(5)?;
                Ok(InboundTemplateRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kernel_type: r.get(2)?,
                    protocol: r.get(3)?,
                    default_port: r.get(4)?,
                    settings: serde_json::from_str(&s).unwrap_or_else(|_| serde_json::json!({})),
                    created_at: r.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn list_inbounds(&self, node_id: Option<&str>) -> Result<Vec<InboundRow>> {
        let node_id = node_id.map(ToOwned::to_owned);
        self.read(move |conn| {
            let mut out = Vec::new();
            if let Some(nid) = node_id {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, template_id, tag, kernel_type, protocol, listen_port, public_port, cert_id,
                            settings_json, override_json, accounting_mode, traffic_multiplier, enabled, hide_direct_in_sub, created_at
                     FROM inbounds WHERE node_id = ?1 ORDER BY listen_port ASC",
                )?;
                let rows = stmt.query_map(params![nid], map_inbound)?;
                for row in rows {
                    out.push(row?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, template_id, tag, kernel_type, protocol, listen_port, public_port, cert_id,
                            settings_json, override_json, accounting_mode, traffic_multiplier, enabled, hide_direct_in_sub, created_at
                     FROM inbounds ORDER BY created_at ASC",
                )?;
                let rows = stmt.query_map([], map_inbound)?;
                for row in rows {
                    out.push(row?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_inbound(&self, id: &str) -> Result<Option<InboundRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, node_id, template_id, tag, kernel_type, protocol, listen_port, public_port, cert_id,
                        settings_json, override_json, accounting_mode, traffic_multiplier, enabled, hide_direct_in_sub, created_at
                 FROM inbounds WHERE id = ?1",
                params![id],
                map_inbound,
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn set_inbound_hide_direct(&self, id: &str, hide: bool) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE inbounds SET hide_direct_in_sub=?2 WHERE id=?1",
                params![id, hide as i64],
            )?;
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_inbound(
        &self,
        id: String,
        node_id: String,
        template_id: Option<String>,
        tag: String,
        kernel_type: String,
        protocol: String,
        listen_port: i64,
        public_port: Option<i64>,
        cert_id: Option<String>,
        settings: serde_json::Value,
        override_json: serde_json::Value,
        accounting_mode: String,
        traffic_multiplier: f64,
        enabled: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let settings_str = settings.to_string();
        let override_str = override_json.to_string();
        let kernel_clone = kernel_type.clone();
        let node_clone = node_id.clone();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO inbounds (id, node_id, template_id, tag, kernel_type, protocol, listen_port, public_port, cert_id,
                                       settings_json, override_json, accounting_mode, traffic_multiplier, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    id, node_id, template_id, tag, kernel_type, protocol, listen_port,
                    public_port, cert_id, settings_str, override_str, accounting_mode,
                    traffic_multiplier, enabled as i64, now
                ],
            )?;
            // Automatically enable the corresponding kernel on this node if enabled
            if enabled {
                conn.execute(
                    "UPDATE node_kernels SET enabled = 1 WHERE node_id = ?1 AND kernel_type = ?2",
                    params![node_clone, kernel_clone],
                )?;
            }
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_inbound(
        &self,
        id: &str,
        tag: &str,
        listen_port: i64,
        public_port: Option<i64>,
        cert_id: Option<String>,
        settings: serde_json::Value,
        override_json: serde_json::Value,
        accounting_mode: &str,
        traffic_multiplier: f64,
        enabled: bool,
    ) -> Result<()> {
        let id = id.to_string();
        let tag = tag.to_string();
        let settings_str = settings.to_string();
        let override_str = override_json.to_string();
        let accounting_mode = accounting_mode.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE inbounds SET tag=?2, listen_port=?3, public_port=?4, cert_id=?5, settings_json=?6,
                 override_json=?7, accounting_mode=?8, traffic_multiplier=?9, enabled=?10 WHERE id=?1",
                params![
                    id, tag, listen_port, public_port, cert_id, settings_str,
                    override_str, accounting_mode, traffic_multiplier, enabled as i64
                ],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_inbound(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM inbounds WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_node_outbounds(&self, node_id: Option<&str>) -> Result<Vec<NodeOutboundRow>> {
        let node_id = node_id.map(ToOwned::to_owned);
        self.read(move |conn| {
            let map_row = |r: &Row| {
                let s: String = r.get(4)?;
                let rr: String = r.get(5)?;
                Ok(NodeOutboundRow {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    tag: r.get(2)?,
                    outbound_type: r.get(3)?,
                    settings: serde_json::from_str(&s).unwrap_or_else(|_| serde_json::json!({})),
                    routing_rules: serde_json::from_str(&rr)
                        .unwrap_or_else(|_| serde_json::json!([])),
                    enabled: r.get::<_, i64>(6)? != 0,
                    created_at: r.get(7)?,
                })
            };
            let mut out = Vec::new();
            if let Some(nid) = node_id {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, tag, outbound_type, settings_json, routing_rules_json, enabled, created_at
                     FROM node_outbounds WHERE node_id = ?1 ORDER BY created_at ASC",
                )?;
                let rows = stmt.query_map(params![nid], map_row)?;
                for r in rows {
                    out.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, tag, outbound_type, settings_json, routing_rules_json, enabled, created_at
                     FROM node_outbounds ORDER BY created_at ASC",
                )?;
                let rows = stmt.query_map([], map_row)?;
                for r in rows {
                    out.push(r?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn upsert_node_outbound(
        &self,
        id: String,
        node_id: String,
        tag: String,
        outbound_type: String,
        settings: serde_json::Value,
        routing_rules: serde_json::Value,
        enabled: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let s = settings.to_string();
        let rr = routing_rules.to_string();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO node_outbounds (id, node_id, tag, outbound_type, settings_json, routing_rules_json, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                 tag=excluded.tag, outbound_type=excluded.outbound_type, settings_json=excluded.settings_json,
                 routing_rules_json=excluded.routing_rules_json, enabled=excluded.enabled",
                params![id, node_id, tag, outbound_type, s, rr, enabled as i64, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_node_outbound(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM node_outbounds WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_forward_rules(&self, node_id: Option<&str>) -> Result<Vec<ForwardRuleRow>> {
        let node_id = node_id.map(ToOwned::to_owned);
        self.read(move |conn| {
            let mut out = Vec::new();
            if let Some(nid) = node_id {
                let mut stmt = conn.prepare(
                    "SELECT id, name, node_id, owner_user_id, engine, protocol, listen_port, target_host, target_port,
                            target_inbound_id, tunnel_mode, tunnel_opts_json, sort_order, up_bytes, down_bytes, enabled, created_at,
                            tunnel_id, exit_port
                     FROM forward_rules WHERE node_id = ?1 ORDER BY sort_order ASC, created_at ASC",
                )?;
                let rows = stmt.query_map(params![nid], map_forward)?;
                for r in rows {
                    out.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, name, node_id, owner_user_id, engine, protocol, listen_port, target_host, target_port,
                            target_inbound_id, tunnel_mode, tunnel_opts_json, sort_order, up_bytes, down_bytes, enabled, created_at,
                            tunnel_id, exit_port
                     FROM forward_rules ORDER BY sort_order ASC, created_at ASC",
                )?;
                let rows = stmt.query_map([], map_forward)?;
                for r in rows {
                    out.push(r?);
                }
            }
            Ok(out)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_forward_rule(
        &self,
        id: String,
        name: String,
        node_id: String,
        engine: String,
        protocol: String,
        listen_port: i64,
        target_host: String,
        target_port: i64,
        target_inbound_id: Option<String>,
        enabled: bool,
    ) -> Result<()> {
        self.upsert_forward_rule_full(
            id,
            name,
            node_id,
            None,
            engine,
            protocol,
            listen_port,
            target_host,
            target_port,
            target_inbound_id,
            "direct".into(),
            serde_json::json!({}),
            0,
            enabled,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_forward_rule_full(
        &self,
        id: String,
        name: String,
        node_id: String,
        owner_user_id: Option<String>,
        engine: String,
        protocol: String,
        listen_port: i64,
        target_host: String,
        target_port: i64,
        target_inbound_id: Option<String>,
        tunnel_mode: String,
        tunnel_opts: serde_json::Value,
        sort_order: i64,
        enabled: bool,
    ) -> Result<()> {
        self.upsert_forward_rule_with_tunnel(
            id,
            name,
            node_id,
            owner_user_id,
            None,
            None,
            engine,
            protocol,
            listen_port,
            target_host,
            target_port,
            target_inbound_id,
            tunnel_mode,
            tunnel_opts,
            sort_order,
            enabled,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_forward_rule_with_tunnel(
        &self,
        id: String,
        name: String,
        node_id: String,
        owner_user_id: Option<String>,
        tunnel_id: Option<String>,
        exit_port: Option<i64>,
        engine: String,
        protocol: String,
        listen_port: i64,
        target_host: String,
        target_port: i64,
        target_inbound_id: Option<String>,
        tunnel_mode: String,
        tunnel_opts: serde_json::Value,
        sort_order: i64,
        enabled: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let opts_str = tunnel_opts.to_string();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO forward_rules (id, name, node_id, owner_user_id, tunnel_id, exit_port, engine, protocol, listen_port, target_host, target_port, target_inbound_id, tunnel_mode, tunnel_opts_json, sort_order, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, node_id=excluded.node_id,
                   owner_user_id=COALESCE(excluded.owner_user_id, forward_rules.owner_user_id),
                   tunnel_id=excluded.tunnel_id, exit_port=excluded.exit_port,
                   engine=excluded.engine, protocol=excluded.protocol,
                   listen_port=excluded.listen_port, target_host=excluded.target_host,
                   target_port=excluded.target_port, target_inbound_id=excluded.target_inbound_id,
                   tunnel_mode=excluded.tunnel_mode, tunnel_opts_json=excluded.tunnel_opts_json,
                   sort_order=excluded.sort_order, enabled=excluded.enabled",
                params![id, name, node_id, owner_user_id, tunnel_id, exit_port, engine, protocol, listen_port, target_host, target_port, target_inbound_id, tunnel_mode, opts_str, sort_order, enabled as i64, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_forward_rule(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM forward_rules WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_tunnels(&self) -> Result<Vec<TunnelRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, tunnel_type, protocol, engine,
                        cert_id, sni, ws_path, insecure_skip_verify, proxy_protocol,
                        traffic_multiplier, billing_mode, port_range_start, port_range_end,
                        blocked_ports_json, default_speed_limit_mbps, is_public, enabled, created_at
                 FROM tunnels ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], map_tunnel)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            hydrate_tunnel_relations(conn, &mut out)?;
            Ok(out)
        })
        .await
    }

    pub async fn get_tunnel(&self, id: &str) -> Result<Option<TunnelRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, tunnel_type, protocol, engine,
                        cert_id, sni, ws_path, insecure_skip_verify, proxy_protocol,
                        traffic_multiplier, billing_mode, port_range_start, port_range_end,
                        blocked_ports_json, default_speed_limit_mbps, is_public, enabled, created_at
                 FROM tunnels WHERE id = ?1",
            )?;
            let mut rows = stmt.query_map(params![id], map_tunnel)?;
            let Some(t) = rows.next().transpose()? else {
                return Ok(None);
            };
            let mut vec = vec![t];
            hydrate_tunnel_relations(conn, &mut vec)?;
            Ok(vec.into_iter().next())
        })
        .await
    }

    pub async fn upsert_tunnel(&self, t: TunnelRow) -> Result<()> {
        let now = if t.created_at > 0 {
            t.created_at
        } else {
            Utc::now().timestamp()
        };
        let blocked_json = serde_json::to_string(&t.blocked_ports)?;
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO tunnels (
                    id, name, tunnel_type, protocol, engine,
                    cert_id, sni, ws_path, insecure_skip_verify, proxy_protocol,
                    traffic_multiplier, billing_mode, port_range_start, port_range_end,
                    blocked_ports_json, default_speed_limit_mbps, is_public, enabled, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
                 ON CONFLICT(id) DO UPDATE SET
                    name=excluded.name,
                    tunnel_type=excluded.tunnel_type,
                    protocol=excluded.protocol,
                    engine=excluded.engine,
                    cert_id=excluded.cert_id,
                    sni=excluded.sni,
                    ws_path=excluded.ws_path,
                    insecure_skip_verify=excluded.insecure_skip_verify,
                    proxy_protocol=excluded.proxy_protocol,
                    traffic_multiplier=excluded.traffic_multiplier,
                    billing_mode=excluded.billing_mode,
                    port_range_start=excluded.port_range_start,
                    port_range_end=excluded.port_range_end,
                    blocked_ports_json=excluded.blocked_ports_json,
                    default_speed_limit_mbps=excluded.default_speed_limit_mbps,
                    is_public=excluded.is_public,
                    enabled=excluded.enabled",
                params![
                    t.id,
                    t.name,
                    t.tunnel_type,
                    t.protocol,
                    t.engine,
                    t.cert_id,
                    t.sni,
                    t.ws_path,
                    t.insecure_skip_verify as i64,
                    t.proxy_protocol as i64,
                    t.traffic_multiplier,
                    t.billing_mode,
                    t.port_range_start,
                    t.port_range_end,
                    blocked_json,
                    t.default_speed_limit_mbps,
                    t.is_public as i64,
                    t.enabled as i64,
                    now
                ],
            )?;

            tx.execute("DELETE FROM tunnel_nodes WHERE tunnel_id = ?1", params![t.id])?;
            for (idx, nid) in t.entry_node_ids.iter().enumerate() {
                tx.execute(
                    "INSERT OR IGNORE INTO tunnel_nodes (tunnel_id, node_id, role, sort_order) VALUES (?1, ?2, 'entry', ?3)",
                    params![t.id, nid, idx as i64],
                )?;
            }
            for (idx, nid) in t.exit_node_ids.iter().enumerate() {
                tx.execute(
                    "INSERT OR IGNORE INTO tunnel_nodes (tunnel_id, node_id, role, sort_order) VALUES (?1, ?2, 'exit', ?3)",
                    params![t.id, nid, idx as i64],
                )?;
            }

            tx.execute("DELETE FROM user_tunnels WHERE tunnel_id = ?1", params![t.id])?;
            for uid in &t.allowed_user_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO user_tunnels (user_id, tunnel_id, speed_limit_mbps, max_rules, created_at) VALUES (?1, ?2, 0, 0, ?3)",
                    params![uid, t.id, now],
                )?;
            }

            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn delete_tunnel(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM tunnels WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn collect_used_ports(
        &self,
        node_ids: Vec<String>,
        exclude_forward_id: Option<String>,
    ) -> Result<std::collections::HashSet<i64>> {
        let tunnels = self.list_tunnels().await.unwrap_or_default();
        let all_forwards = self.list_forward_rules(None).await.unwrap_or_default();
        let node_set: std::collections::HashSet<String> = node_ids.iter().cloned().collect();
        let mut used = std::collections::HashSet::new();

        for nid in &node_ids {
            if let Ok(inbs) = self.list_inbounds(Some(nid)).await {
                for i in inbs {
                    if i.enabled {
                        used.insert(i.listen_port);
                    }
                }
            }
            if let Ok(muxes) = self.list_sni_mux_rules(Some(nid)).await {
                for m in muxes {
                    if m.enabled {
                        used.insert(m.listen_port);
                    }
                }
            }
        }

        let tunnel_map: std::collections::HashMap<String, TunnelRow> =
            tunnels.into_iter().map(|t| (t.id.clone(), t)).collect();
        for f in all_forwards {
            if !f.enabled {
                continue;
            }
            if exclude_forward_id.as_deref() == Some(f.id.as_str()) {
                continue;
            }
            if node_set.contains(&f.node_id) {
                used.insert(f.listen_port);
            }
            if let Some(tid) = &f.tunnel_id {
                if let Some(t) = tunnel_map.get(tid) {
                    if t.entry_node_ids.iter().any(|nid| node_set.contains(nid)) {
                        used.insert(f.listen_port);
                    }
                    if let Some(ep) = f.exit_port {
                        if t.exit_node_ids.iter().any(|nid| node_set.contains(nid)) {
                            used.insert(ep);
                        }
                    }
                }
            }
        }
        Ok(used)
    }

    pub async fn allocate_port_for_nodes(
        &self,
        node_ids: Vec<String>,
        range_start: i64,
        range_end: i64,
        blocked_ports: &[i64],
        exclude_forward_id: Option<String>,
    ) -> Result<Option<i64>> {
        let used = self.collect_used_ports(node_ids, exclude_forward_id).await?;
        let blocked: std::collections::HashSet<i64> = blocked_ports.iter().copied().collect();
        let lo = range_start.clamp(1024, 65535);
        let hi = range_end.clamp(lo, 65535);
        for p in lo..=hi {
            if !used.contains(&p) && !blocked.contains(&p) {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}
