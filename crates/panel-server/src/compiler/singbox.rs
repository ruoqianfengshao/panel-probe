use serde_json::{json, Value};

use crate::db::models::{InboundRow, NodeOutboundRow, UserRow};
use shared_proto::{derive_ss2022_user_key, inbound_user_tag, kernel_user_tag};

use super::merge_safe_override;

pub fn compile_singbox_config(
    inbounds: &[&InboundRow],
    outbounds: &[&NodeOutboundRow],
    inbound_users: &std::collections::HashMap<String, Vec<&UserRow>>,
    cert_paths: &std::collections::HashMap<String, (String, String)>,
    blocked_user_ips: &std::collections::BTreeMap<String, Vec<String>>,
    stats_port: u16,
) -> Value {
    let mut sb_inbounds = Vec::new();
    let mut stats_users = Vec::new();
    let mut stats_inbounds = Vec::new();
    let mut user_auth_names: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();

    for inb in inbounds {
        let users = inbound_users
            .get(&inb.id)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        stats_inbounds.push(inb.tag.clone());
        let is_naive = inb.protocol == "naive";
        for u in users {
            let utag = kernel_user_tag(&u.id);
            let auth_tag = if is_naive {
                utag.clone()
            } else {
                inbound_user_tag(&u.id, &inb.id)
            };
            if !stats_users.contains(&auth_tag) {
                stats_users.push(auth_tag.clone());
            }
            let entry = user_auth_names.entry(utag).or_default();
            if !entry.contains(&auth_tag) {
                entry.push(auth_tag);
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
            "vless-reality" | "vless-ws" | "vless-grpc" | "vless" => {
                let is_reality = inb.protocol == "vless-reality";
                let flow = if is_reality {
                    s.get("flow").and_then(|v| v.as_str()).unwrap_or("xtls-rprx-vision")
                } else {
                    ""
                };
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        let mut obj = json!({ "name": inbound_user_tag(&u.id, &inb.id), "uuid": u.proxy_uuid });
                        if !flow.is_empty() {
                            obj["flow"] = Value::String(flow.to_string());
                        }
                        obj
                    })
                    .collect();

                let mut base = json!({
                    "type": "vless",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users
                });

                if is_reality {
                    let sni = s.get("server_name").and_then(|v| v.as_str()).unwrap_or("www.microsoft.com");
                    let hs_server = s.get("handshake_server").and_then(|v| v.as_str()).unwrap_or(sni);
                    let hs_port = s.get("handshake_port").and_then(|v| v.as_u64()).unwrap_or(443);
                    let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                    let short_id = s.get("short_id").and_then(|v| v.as_str()).unwrap_or("0123456789abcdef");
                    base["tls"] = json!({
                        "enabled": true,
                        "server_name": sni,
                        "reality": {
                            "enabled": true,
                            "handshake": { "server": hs_server, "server_port": hs_port },
                            "private_key": priv_key,
                            "short_id": [short_id]
                        }
                    });
                } else if let Some(tls) = tls_block {
                    base["tls"] = tls;
                }

                let transport = if inb.protocol == "vless-ws" {
                    "ws"
                } else if inb.protocol == "vless-grpc" {
                    "grpc"
                } else {
                    s.get("network").and_then(|v| v.as_str()).unwrap_or("tcp")
                };
                let path = s.get("path").and_then(|v| v.as_str()).unwrap_or("/ws");
                match transport {
                    "ws" => {
                        base["transport"] = json!({ "type": "ws", "path": path });
                    }
                    "grpc" => {
                        base["transport"] = json!({ "type": "grpc", "service_name": path.trim_start_matches('/') });
                    }
                    _ => {}
                }
                base
            }
            "naive" => {
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "username": kernel_user_tag(&u.id), "password": u.proxy_password }))
                    .collect();
                json!({
                    "type": "naive",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "users": sb_users,
                    "tls": tls_block.unwrap_or_else(|| json!({ "enabled": true }))
                })
            }
            "shadowtls" => {
                let hs_server = s.get("handshake_server").and_then(|v| v.as_str()).unwrap_or("www.icloud.com");
                let hs_port = s.get("handshake_port").and_then(|v| v.as_u64()).unwrap_or(443);
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": inbound_user_tag(&u.id, &inb.id), "password": u.proxy_password }))
                    .collect();
                let mut base = json!({
                    "type": "shadowtls",
                    "tag": inb.tag,
                    "listen": "::",
                    "listen_port": inb.listen_port,
                    "version": 3,
                    "users": sb_users,
                    "handshake": {
                        "server": hs_server,
                        "server_port": hs_port
                    },
                    "strict_mode": true
                });
                if let Some(detour) = s.get("detour").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
                    base["detour"] = Value::String(detour.to_string());
                }
                base
            }
            "hy2" | "hysteria2" => {
                let up_mbps = s.get("up_mbps").and_then(|v| v.as_u64()).unwrap_or(200);
                let down_mbps = s.get("down_mbps").and_then(|v| v.as_u64()).unwrap_or(500);
                let masquerade = s.get("masquerade").and_then(|v| v.as_str()).unwrap_or("https://www.bing.com");
                let sb_users: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "name": inbound_user_tag(&u.id, &inb.id), "password": u.proxy_password }))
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
                            "name": inbound_user_tag(&u.id, &inb.id),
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
                        json!({ "name": inbound_user_tag(&u.id, &inb.id), "password": pw })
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
                    .map(|u| json!({ "name": inbound_user_tag(&u.id, &inb.id), "password": u.proxy_password }))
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
                    .map(|u| json!({ "name": inbound_user_tag(&u.id, &inb.id), "password": u.proxy_password }))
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
                    .map(|u| json!({ "name": inbound_user_tag(&u.id, &inb.id), "uuid": u.proxy_uuid, "alterId": 0 }))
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
    for (utag, ips) in blocked_user_ips {
        if ips.is_empty() {
            continue;
        }
        if let Some(auth_names) = user_auth_names.get(utag) {
            if !auth_names.is_empty() {
                route_rules.push(json!({
                    "auth_user": auth_names,
                    "source_ip_cidr": ips,
                    "outbound": "block"
                }));
            }
        }
    }

    for ob in outbounds {
        let s = &ob.settings;
        match ob.outbound_type.as_str() {
            "warp" | "wireguard" => {
                let is_warp = ob.outbound_type == "warp";
                let endpoint = s
                    .get("endpoint")
                    .or_else(|| s.get("server"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(if is_warp { "engage.cloudflareclient.com" } else { "" });
                let port = s
                    .get("port")
                    .or_else(|| s.get("server_port"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(if is_warp { 2408 } else { 51820 });
                let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                let pub_key = s
                    .get("peer_public_key")
                    .and_then(|v| v.as_str())
                    .unwrap_or(if is_warp {
                        "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo="
                    } else {
                        ""
                    });
                let local_addr = s
                    .get("local_address")
                    .cloned()
                    .unwrap_or_else(|| json!(["172.16.0.2/32"]));
                let mut wg = json!({
                    "type": "wireguard",
                    "tag": ob.tag,
                    "server": endpoint,
                    "server_port": port,
                    "local_address": local_addr,
                    "private_key": priv_key,
                    "peer_public_key": pub_key
                });
                if let Some(psk) = s
                    .get("preshared_key")
                    .or_else(|| s.get("pre_shared_key"))
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                {
                    wg["pre_shared_key"] = Value::String(psk.to_string());
                }
                if let Some(mtu) = s.get("mtu").and_then(|v| v.as_u64()) {
                    wg["mtu"] = json!(mtu);
                }
                if let Some(reserved) = s.get("reserved") {
                    wg["reserved"] = reserved.clone();
                } else if is_warp {
                    wg["reserved"] = json!([0, 0, 0]);
                }
                sb_outbounds.push(wg);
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
            "http" | "https" => {
                let default_port: u64 = if ob.outbound_type == "https" {
                    443
                } else {
                    8080
                };
                let mut out = json!({
                    "type": "http",
                    "tag": ob.tag,
                    "server": s.get("server").and_then(|v| v.as_str()).unwrap_or("127.0.0.1"),
                    "server_port": s.get("port").and_then(|v| v.as_u64()).unwrap_or(default_port)
                });

                if let Some(username) = s
                    .get("username")
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                {
                    out["username"] = Value::String(username.to_string());
                    out["password"] = Value::String(
                        s.get("password")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                }

                if ob.outbound_type == "https" {
                    let mut tls = json!({ "enabled": true });
                    if let Some(sni) = s
                        .get("sni")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                    {
                        tls["server_name"] = Value::String(sni.to_string());
                    }
                    if let Some(insecure) = s.get("skip_cert_verify").and_then(|v| v.as_bool()) {
                        tls["insecure"] = Value::Bool(insecure);
                    }
                    out["tls"] = tls;
                }

                sb_outbounds.push(out);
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
