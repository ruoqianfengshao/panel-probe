use serde_json::{json, Value};

use crate::db::models::{InboundRow, NodeOutboundRow, UserRow};
use shared_proto::kernel_user_tag;

use super::merge_safe_override;

pub fn compile_xray_config(
    inbounds: &[&InboundRow],
    outbounds: &[&NodeOutboundRow],
    inbound_users: &std::collections::HashMap<String, Vec<&UserRow>>,
    cert_paths: &std::collections::HashMap<String, (String, String)>,
    api_port: u16,
) -> Value {
    let mut xray_inbounds = vec![json!({
        "tag": "api",
        "listen": "127.0.0.1",
        "port": api_port,
        "protocol": "dokodemo-door",
        "settings": { "address": "127.0.0.1" }
    })];

    for inb in inbounds {
        let users = inbound_users
            .get(&inb.id)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let s = &inb.settings;

        let tls_settings = inb.cert_id.as_ref().and_then(|cid| cert_paths.get(cid)).map(|(cert, key)| {
            json!({
                "certificates": [{ "certificateFile": cert, "keyFile": key }]
            })
        });

        let mut obj = match inb.protocol.as_str() {
            "vless-reality" | "vless" => {
                let flow = s.get("flow").and_then(|v| v.as_str()).unwrap_or("xtls-rprx-vision");
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        json!({
                            "id": u.proxy_uuid,
                            "email": kernel_user_tag(&u.id),
                            "flow": flow
                        })
                    })
                    .collect();

                let stream_settings = if inb.protocol == "vless-reality" {
                    let sni = s.get("server_name").and_then(|v| v.as_str()).unwrap_or("www.apple.com");
                    let dest = s.get("dest").and_then(|v| v.as_str()).unwrap_or("www.apple.com:443");
                    let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                    let short_id = s.get("short_id").and_then(|v| v.as_str()).unwrap_or("0123456789abcdef");
                    json!({
                        "network": s.get("network").and_then(|v| v.as_str()).unwrap_or("tcp"),
                        "security": "reality",
                        "realitySettings": {
                            "show": false,
                            "dest": dest,
                            "xver": 0,
                            "serverNames": [sni],
                            "privateKey": priv_key,
                            "shortIds": [short_id]
                        }
                    })
                } else {
                    let net = s.get("network").and_then(|v| v.as_str()).unwrap_or("xhttp");
                    let path = s.get("path").and_then(|v| v.as_str()).unwrap_or("/ray");
                    let mut ss = json!({
                        "network": net,
                        "security": if tls_settings.is_some() { "tls" } else { "none" }
                    });
                    if let Some(ts) = tls_settings {
                        ss["tlsSettings"] = ts;
                    }
                    match net {
                        "xhttp" => ss["xhttpSettings"] = json!({ "path": path }),
                        "ws" => ss["wsSettings"] = json!({ "path": path }),
                        "grpc" => ss["grpcSettings"] = json!({ "serviceName": path.trim_start_matches('/') }),
                        _ => {}
                    }
                    ss
                };

                json!({
                    "tag": inb.tag,
                    "listen": "::",
                    "port": inb.listen_port,
                    "protocol": "vless",
                    "settings": {
                        "clients": clients,
                        "decryption": "none"
                    },
                    "streamSettings": stream_settings,
                    "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
                })
            }
            "vmess" => {
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "id": u.proxy_uuid, "email": kernel_user_tag(&u.id) }))
                    .collect();
                let path = s.get("path").and_then(|v| v.as_str()).unwrap_or("/vmess");
                let mut ss = json!({
                    "network": s.get("network").and_then(|v| v.as_str()).unwrap_or("ws"),
                    "wsSettings": { "path": path }
                });
                if let Some(ts) = tls_settings {
                    ss["security"] = Value::String("tls".into());
                    ss["tlsSettings"] = ts;
                }
                json!({
                    "tag": inb.tag,
                    "listen": "::",
                    "port": inb.listen_port,
                    "protocol": "vmess",
                    "settings": { "clients": clients },
                    "streamSettings": ss
                })
            }
            "trojan" => {
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "password": u.proxy_password, "email": kernel_user_tag(&u.id) }))
                    .collect();
                json!({
                    "tag": inb.tag,
                    "listen": "::",
                    "port": inb.listen_port,
                    "protocol": "trojan",
                    "settings": { "clients": clients },
                    "streamSettings": {
                        "network": "tcp",
                        "security": "tls",
                        "tlsSettings": tls_settings.unwrap_or_else(|| json!({}))
                    }
                })
            }
            _ => json!({
                "tag": inb.tag,
                "listen": "::",
                "port": inb.listen_port,
                "protocol": inb.protocol
            }),
        };

        merge_safe_override(&mut obj, &inb.override_json);
        xray_inbounds.push(obj);
    }

    let mut xray_outbounds = vec![
        json!({ "tag": "direct", "protocol": "freedom" }),
        json!({ "tag": "block", "protocol": "blackhole" }),
    ];
    let mut routing_rules = vec![json!({
        "type": "field",
        "inboundTag": ["api"],
        "outboundTag": "api"
    })];

    for ob in outbounds {
        let s = &ob.settings;
        match ob.outbound_type.as_str() {
            "warp" => {
                let endpoint = s.get("endpoint").and_then(|v| v.as_str()).unwrap_or("engage.cloudflareclient.com:2408");
                let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                let pub_key = s.get("peer_public_key").and_then(|v| v.as_str()).unwrap_or("bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=");
                let addr = s.get("local_address").cloned().unwrap_or_else(|| json!(["172.16.0.2/32"]));
                let reserved = s.get("reserved").cloned().unwrap_or_else(|| json!([0, 0, 0]));
                xray_outbounds.push(json!({
                    "tag": ob.tag,
                    "protocol": "wireguard",
                    "settings": {
                        "secretKey": priv_key,
                        "address": addr,
                        "peers": [{ "publicKey": pub_key, "endpoint": endpoint }],
                        "reserved": reserved
                    }
                }));
            }
            "socks" => {
                xray_outbounds.push(json!({
                    "tag": ob.tag,
                    "protocol": "socks",
                    "settings": {
                        "servers": [{
                            "address": s.get("server").and_then(|v| v.as_str()).unwrap_or("127.0.0.1"),
                            "port": s.get("port").and_then(|v| v.as_u64()).unwrap_or(1080)
                        }]
                    }
                }));
            }
            _ => {}
        }

        if let Some(rules) = ob.routing_rules.as_array() {
            for r in rules {
                let mut rule = r.clone();
                if let Some(obj) = rule.as_object_mut() {
                    obj.insert("type".into(), Value::String("field".into()));
                    obj.insert("outboundTag".into(), Value::String(ob.tag.clone()));
                }
                routing_rules.push(rule);
            }
        }
    }

    json!({
        "log": { "loglevel": "warning" },
        "stats": {},
        "api": {
            "tag": "api",
            "services": ["HandlerService", "StatsService"]
        },
        "policy": {
            "levels": {
                "0": {
                    "statsUserUplink": true,
                    "statsUserDownlink": true
                }
            },
            "system": {
                "statsInboundUplink": true,
                "statsInboundDownlink": true
            }
        },
        "inbounds": xray_inbounds,
        "outbounds": xray_outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": routing_rules
        }
    })
}
