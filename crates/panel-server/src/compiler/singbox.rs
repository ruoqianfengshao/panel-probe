use serde_json::{json, Value};

use crate::db::models::{InboundRow, NodeOutboundRow, UserRow};
use shared_proto::{derive_ss2022_user_key, kernel_user_tag};

use super::merge_safe_override;

pub fn compile_singbox_config(
    inbounds: &[&InboundRow],
    outbounds: &[&NodeOutboundRow],
    inbound_users: &std::collections::HashMap<String, Vec<&UserRow>>,
    cert_paths: &std::collections::HashMap<String, (String, String)>,
    stats_port: u16,
) -> Value {
    let mut sb_inbounds = Vec::new();
    let mut stats_users = Vec::new();
    let mut stats_inbounds = Vec::new();

    for inb in inbounds {
        let users = inbound_users
            .get(&inb.id)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        stats_inbounds.push(inb.tag.clone());
        for u in users {
            let tag = kernel_user_tag(&u.id);
            if !stats_users.contains(&tag) {
                stats_users.push(tag);
            }
        }

        let s = &inb.settings;
        let tls_block = inb.cert_id.as_ref().and_then(|cid| cert_paths.get(cid)).map(|(cert, key)| {
            json!({
                "enabled": true,
                "certificate_path": cert,
                "key_path": key
            })
        });

        let mut obj = match inb.protocol.as_str() {
            "vless-reality" => {
                let sni = s.get("server_name").and_then(|v| v.as_str()).unwrap_or("www.microsoft.com");
                let hs_server = s.get("handshake_server").and_then(|v| v.as_str()).unwrap_or(sni);
                let hs_port = s.get("handshake_port").and_then(|v| v.as_u64()).unwrap_or(443);
                let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                let short_id = s.get("short_id").and_then(|v| v.as_str()).unwrap_or("0123456789abcdef");
                let flow = s.get("flow").and_then(|v| v.as_str()).unwrap_or("xtls-rprx-vision");
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": kernel_user_tag(&u.id), "uuid": u.proxy_uuid, "flow": flow }))
                    .collect();
                json!({
                    "type": "vless",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users,
                    "tls": {
                        "enabled": true,
                        "server_name": sni,
                        "reality": {
                            "enabled": true,
                            "handshake": { "server": hs_server, "server_port": hs_port },
                            "private_key": priv_key,
                            "short_id": [short_id]
                        }
                    }
                })
            }
            "hy2" | "hysteria2" => {
                let up_mbps = s.get("up_mbps").and_then(|v| v.as_u64()).unwrap_or(200);
                let down_mbps = s.get("down_mbps").and_then(|v| v.as_u64()).unwrap_or(500);
                let masquerade = s.get("masquerade").and_then(|v| v.as_str()).unwrap_or("https://www.bing.com");
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": kernel_user_tag(&u.id), "password": u.proxy_password }))
                    .collect();
                let mut base = json!({
                    "type": "hysteria2",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "up_mbps": up_mbps,
                    "down_mbps": down_mbps,
                    "users": sb_users,
                    "masquerade": masquerade,
                    "tls": tls_block.unwrap_or_else(|| json!({ "enabled": true }))
                });
                if let Some(obfs_pw) = s.get("obfs_password").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
                    base["obfs"] = json!({ "type": "salamander", "password": obfs_pw });
                }
                base
            }
            "tuic" => {
                let cc = s.get("congestion_control").and_then(|v| v.as_str()).unwrap_or("bbr");
                let zero_rtt = s.get("zero_rtt_handshake").and_then(|v| v.as_bool()).unwrap_or(true);
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        json!({
                            "name": kernel_user_tag(&u.id),
                            "uuid": u.proxy_uuid,
                            "password": u.proxy_password
                        })
                    })
                    .collect();
                json!({
                    "type": "tuic",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users,
                    "congestion_control": cc,
                    "zero_rtt_handshake": zero_rtt,
                    "tls": tls_block.unwrap_or_else(|| json!({ "enabled": true }))
                })
            }
            "ss2022" | "shadowsocks" => {
                let method = s.get("method").and_then(|v| v.as_str()).unwrap_or("2022-blake3-aes-128-gcm");
                let key_len = if method.contains("256") || method.contains("chacha20") { 32 } else { 16 };
                let server_pw = s.get("server_password").and_then(|v| v.as_str()).unwrap_or("");
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        let pw = if method.starts_with("2022-") {
                            derive_ss2022_user_key(&u.proxy_password, key_len, &inb.id)
                        } else {
                            u.proxy_password.clone()
                        };
                        json!({ "name": kernel_user_tag(&u.id), "password": pw })
                    })
                    .collect();
                json!({
                    "type": "shadowsocks",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "method": method,
                    "password": server_pw,
                    "users": sb_users
                })
            }
            "anytls" => {
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": kernel_user_tag(&u.id), "password": u.proxy_password }))
                    .collect();
                json!({
                    "type": "anytls",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users,
                    "tls": tls_block.unwrap_or_else(|| json!({ "enabled": true }))
                })
            }
            "trojan" => {
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": kernel_user_tag(&u.id), "password": u.proxy_password }))
                    .collect();
                json!({
                    "type": "trojan",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users,
                    "tls": tls_block.unwrap_or_else(|| json!({ "enabled": true }))
                })
            }
            "vmess" => {
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": kernel_user_tag(&u.id), "uuid": u.proxy_uuid, "alterId": 0 }))
                    .collect();
                let mut base = json!({
                    "type": "vmess",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users
                });
                if let Some(tls) = tls_block {
                    base["tls"] = tls;
                }
                base
            }
            _ => json!({
                "type": inb.protocol,
                "tag": inb.tag,
                "listen": "::",
                "listen_port": inb.listen_port
            }),
        };

        merge_safe_override(&mut obj, &inb.override_json);
        sb_inbounds.push(obj);
    }

    let mut sb_outbounds = vec![
        json!({ "type": "direct", "tag": "direct" }),
        json!({ "type": "block", "tag": "block" }),
    ];
    let mut route_rules = Vec::new();

    for ob in outbounds {
        let s = &ob.settings;
        match ob.outbound_type.as_str() {
            "warp" => {
                let endpoint = s.get("endpoint").and_then(|v| v.as_str()).unwrap_or("engage.cloudflareclient.com");
                let port = s.get("port").and_then(|v| v.as_u64()).unwrap_or(2408);
                let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                let pub_key = s.get("peer_public_key").and_then(|v| v.as_str()).unwrap_or("bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=");
                let local_addr = s.get("local_address").cloned().unwrap_or_else(|| json!(["172.16.0.2/32"]));
                let reserved = s.get("reserved").cloned().unwrap_or_else(|| json!([0, 0, 0]));
                sb_outbounds.push(json!({
                    "type": "wireguard",
                    "tag": ob.tag,
                    "server": endpoint,
                    "server_port": port,
                    "local_address": local_addr,
                    "private_key": priv_key,
                    "peer_public_key": pub_key,
                    "reserved": reserved
                }));
            }
            "socks" => {
                sb_outbounds.push(json!({
                    "type": "socks",
                    "tag": ob.tag,
                    "server": s.get("server").and_then(|v| v.as_str()).unwrap_or("127.0.0.1"),
                    "server_port": s.get("port").and_then(|v| v.as_u64()).unwrap_or(1080),
                    "username": s.get("username").and_then(|v| v.as_str()).unwrap_or(""),
                    "password": s.get("password").and_then(|v| v.as_str()).unwrap_or("")
                }));
            }
            _ => {}
        }

        if let Some(rules) = ob.routing_rules.as_array() {
            for r in rules {
                let mut rule = r.clone();
                if let Some(obj) = rule.as_object_mut() {
                    obj.insert("outbound".into(), Value::String(ob.tag.clone()));
                }
                route_rules.push(rule);
            }
        }
    }

    json!({
        "log": { "level": "warn", "timestamp": true },
        "inbounds": sb_inbounds,
        "outbounds": sb_outbounds,
        "route": {
            "rules": route_rules,
            "final": "direct"
        },
        "experimental": {
            "clash_api": {
                "external_controller": "127.0.0.1:9090"
            },
            "v2ray_api": {
                "listen": format!("127.0.0.1:{stats_port}"),
                "stats": {
                    "enabled": true,
                    "inbounds": stats_inbounds,
                    "users": stats_users
                }
            }
        }
    })
}
