use serde_json::{json, Value};

use crate::db::models::{InboundRow, NodeOutboundRow, UserRow};
use shared_proto::inbound_user_tag;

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
            "vless-reality" | "vless-xhttp" | "vless-ws" | "vless-grpc" | "vless" => {
                let is_reality = inb.protocol == "vless-reality";
                let net = if inb.protocol == "vless-xhttp" {
                    "xhttp"
                } else if inb.protocol == "vless-ws" {
                    "ws"
                } else if inb.protocol == "vless-grpc" {
                    "grpc"
                } else {
                    s.get("network").and_then(|v| v.as_str()).unwrap_or(if is_reality { "tcp" } else { "xhttp" })
                };
                let flow = if is_reality || net == "tcp" {
                    s.get("flow").and_then(|v| v.as_str()).unwrap_or("xtls-rprx-vision")
                } else {
                    ""
                };
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        json!({
                            "id": u.proxy_uuid,
                            "email": inbound_user_tag(&u.id, &inb.id),
                            "flow": flow
                        })
                    })
                    .collect();

                let stream_settings = if is_reality {
                    let sni = s.get("server_name").and_then(|v| v.as_str()).unwrap_or("www.tesla.com");
                    let dest = s.get("dest").and_then(|v| v.as_str()).unwrap_or("www.tesla.com:443");
                    let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                    let short_id = s.get("short_id").and_then(|v| v.as_str()).unwrap_or("0123456789abcdef");
                    let xver = s.get("xver").and_then(|v| v.as_u64()).unwrap_or(0);
                    json!({
                        "network": net,
                        "security": "reality",
                        "realitySettings": {
                            "show": false,
                            "dest": dest,
                            "xver": xver,
                            "serverNames": [sni],
                            "privateKey": priv_key,
                            "shortIds": [short_id]
                        }
                    })
                } else {
                    let path = s.get("path").and_then(|v| v.as_str()).unwrap_or("/ray");
                    let mode = s.get("mode").and_then(|v| v.as_str()).unwrap_or("auto");
                    let mut ss = json!({
                        "network": net,
                        "security": if tls_settings.is_some() { "tls" } else { "none" }
                    });
                    if let Some(ts) = tls_settings {
                        ss["tlsSettings"] = ts;
                    }
                    match net {
                        "xhttp" => ss["xhttpSettings"] = json!({ "path": path, "mode": mode }),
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
            "ss2022" | "shadowsocks" => {
                let method = s.get("method").and_then(|v| v.as_str()).unwrap_or("2022-blake3-aes-128-gcm");
                let key_len = if method.contains("256") || method.contains("chacha20") { 32 } else { 16 };
                let server_pw = s.get("server_password").and_then(|v| v.as_str()).unwrap_or("");
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| {
                        let pw = if method.starts_with("2022-") {
                            shared_proto::derive_ss2022_user_key(&u.proxy_password, key_len, &inb.id)
                        } else {
                            u.proxy_password.clone()
                        };
                        json!({
                            "password": pw,
                            "email": inbound_user_tag(&u.id, &inb.id)
                        })
                    })
                    .collect();
                let mut ss_settings = json!({
                    "method": method,
                    "clients": clients,
                    "network": "tcp,udp"
                });
                if method.starts_with("2022-") && !server_pw.is_empty() {
                    ss_settings["password"] = json!(server_pw);
                }
                json!({
                    "tag": inb.tag,
                    "listen": "::",
                    "port": inb.listen_port,
                    "protocol": "shadowsocks",
                    "settings": ss_settings
                })
            }
            "vmess" => {
                let clients: Vec<Value> = users
                    .iter()
                    .map(|u| json!({ "id": u.proxy_uuid, "email": inbound_user_tag(&u.id, &inb.id) }))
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
                    .map(|u| json!({ "password": u.proxy_password, "email": inbound_user_tag(&u.id, &inb.id) }))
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
            "warp" | "wireguard" => {
                let is_warp = ob.outbound_type == "warp";
                let endpoint = if let Some(ep) = s.get("endpoint").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
                    if ep.contains(':') {
                        ep.to_string()
                    } else {
                        let p = s.get("port").and_then(|v| v.as_u64()).unwrap_or(if is_warp { 2408 } else { 51820 });
                        format!("{ep}:{p}")
                    }
                } else if let Some(srv) = s.get("server").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
                    let p = s.get("port").or_else(|| s.get("server_port")).and_then(|v| v.as_u64()).unwrap_or(if is_warp { 2408 } else { 51820 });
                    if srv.contains(':') && !srv.starts_with('[') {
                        format!("[{srv}]:{p}")
                    } else {
                        format!("{srv}:{p}")
                    }
                } else if is_warp {
                    "engage.cloudflareclient.com:2408".to_string()
                } else {
                    String::new()
                };
                let priv_key = s.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
                let pub_key = s
                    .get("peer_public_key")
                    .and_then(|v| v.as_str())
                    .unwrap_or(if is_warp {
                        "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo="
                    } else {
                        ""
                    });
                let addr = s.get("local_address").cloned().unwrap_or_else(|| json!(["172.16.0.2/32"]));
                let mut peer = json!({ "publicKey": pub_key, "endpoint": endpoint });
                if let Some(psk) = s
                    .get("preshared_key")
                    .or_else(|| s.get("pre_shared_key"))
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                {
                    peer["preSharedKey"] = Value::String(psk.to_string());
                }
                let mut settings = json!({
                    "secretKey": priv_key,
                    "address": addr,
                    "peers": [peer]
                });
                if let Some(reserved) = s.get("reserved") {
                    settings["reserved"] = reserved.clone();
                } else if is_warp {
                    settings["reserved"] = json!([0, 0, 0]);
                }
                if let Some(mtu) = s.get("mtu").and_then(|v| v.as_u64()) {
                    settings["mtu"] = json!(mtu);
                }
                xray_outbounds.push(json!({
                    "tag": ob.tag,
                    "protocol": "wireguard",
                    "settings": settings
                }));
            }
            "socks" => {
                let mut server = json!({
                    "address": s.get("server").and_then(|v| v.as_str()).unwrap_or("127.0.0.1"),
                    "port": s.get("port").and_then(|v| v.as_u64()).unwrap_or(1080)
                });
                if let Some(username) = s
                    .get("username")
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                {
                    server["users"] = json!([{
                        "user": username,
                        "pass": s.get("password").and_then(|v| v.as_str()).unwrap_or("")
                    }]);
                }
                xray_outbounds.push(json!({
                    "tag": ob.tag,
                    "protocol": "socks",
                    "settings": { "servers": [server] }
                }));
            }
            "http" | "https" => {
                let default_port: u64 = if ob.outbound_type == "https" {
                    443
                } else {
                    8080
                };
                let mut server = json!({
                    "address": s.get("server").and_then(|v| v.as_str()).unwrap_or("127.0.0.1"),
                    "port": s.get("port").and_then(|v| v.as_u64()).unwrap_or(default_port)
                });
                if let Some(username) = s
                    .get("username")
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                {
                    server["users"] = json!([{
                        "user": username,
                        "pass": s.get("password").and_then(|v| v.as_str()).unwrap_or("")
                    }]);
                }

                let mut out = json!({
                    "tag": ob.tag,
                    "protocol": "http",
                    "settings": { "servers": [server] }
                });

                if ob.outbound_type == "https" {
                    let mut tls = json!({});
                    if let Some(sni) = s
                        .get("sni")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                    {
                        tls["serverName"] = Value::String(sni.to_string());
                    }
                    if let Some(pin) = s
                        .get("pinned_peer_cert_sha256")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                    {
                        tls["pinnedPeerCertSha256"] = Value::String(pin.to_string());
                    }
                    out["streamSettings"] = json!({
                        "network": "tcp",
                        "security": "tls",
                        "tlsSettings": tls
                    });
                }

                xray_outbounds.push(out);
            }
            _ => {}
        }

        if let Some(rules) = ob.routing_rules.as_array() {
            for r in rules {
                if let Some(obj) = r.as_object() {
                    let mut rule = serde_json::Map::new();
                    rule.insert("type".into(), Value::String("field".into()));
                    rule.insert("outboundTag".into(), Value::String(ob.tag.clone()));

                    let mut domains: Vec<Value> = obj
                        .get("domain")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if let Some(ds) = obj.get("domain_suffix").and_then(|v| v.as_array()) {
                        for d in ds {
                            if let Some(s) = d.as_str() {
                                domains.push(Value::String(format!("domain:{s}")));
                            }
                        }
                    }
                    if let Some(gs) = obj.get("geosite").and_then(|v| v.as_array()) {
                        for g in gs {
                            if let Some(s) = g.as_str() {
                                domains.push(Value::String(format!("geosite:{s}")));
                            }
                        }
                    }
                    if !domains.is_empty() {
                        rule.insert("domain".into(), Value::Array(domains));
                    }

                    let mut ips: Vec<Value> = obj
                        .get("ip")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if let Some(cidrs) = obj.get("ip_cidr").and_then(|v| v.as_array()) {
                        for c in cidrs {
                            if c.as_str().is_some() {
                                ips.push(c.clone());
                            }
                        }
                    }
                    if let Some(gi) = obj.get("geoip").and_then(|v| v.as_array()) {
                        for g in gi {
                            if let Some(s) = g.as_str() {
                                ips.push(Value::String(format!("geoip:{s}")));
                            }
                        }
                    }
                    if !ips.is_empty() {
                        rule.insert("ip".into(), Value::Array(ips));
                    }

                    for (k, v) in obj {
                        if !matches!(
                            k.as_str(),
                            "domain" | "domain_suffix" | "geosite" | "ip" | "ip_cidr" | "geoip" | "type" | "outboundTag"
                        ) {
                            rule.insert(k.clone(), v.clone());
                        }
                    }

                    routing_rules.push(Value::Object(rule));
                }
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
