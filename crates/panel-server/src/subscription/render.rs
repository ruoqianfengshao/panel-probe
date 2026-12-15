use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::models::{RuleProviderRow, SubTemplateRow};
use super::parser::{sanitize_node_name, ProxyNode};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProxyGroupSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub group_type: String, // select | url-test | fallback | load-balance
    #[serde(default)]
    pub include_all: bool,
    #[serde(default)]
    pub filter_regex: String,
    #[serde(default)]
    pub extra_proxies: Vec<String>,
    /// Optional client-side relay/chain: forces proxies in this group to route via `dialer_proxy`.
    #[serde(default)]
    pub dialer_proxy: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub interval: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RenameRule {
    pub pattern: String,
    pub replace: String,
}

fn is_notice_node(n: &ProxyNode) -> bool {
    n.extra.get("_notice").and_then(|v| v.as_bool()) == Some(true)
}

pub fn apply_rename_rules(nodes: &mut [ProxyNode], rules: &[RenameRule]) {
    let compiled: Vec<(Regex, &str)> = rules
        .iter()
        .filter_map(|r| Regex::new(&r.pattern).ok().map(|re| (re, r.replace.as_str())))
        .collect();
    if compiled.is_empty() {
        return;
    }
    for n in nodes {
        let mut name = n.name.clone();
        for (re, rep) in &compiled {
            name = re.replace_all(&name, *rep).into_owned();
        }
        n.name = sanitize_node_name(&name);
    }
}

pub fn render_subscription(
    client: &str,
    nodes: &[ProxyNode],
    template: Option<&SubTemplateRow>,
    rule_providers: &[RuleProviderRow],
    sub_base_url: &str,
) -> (String, &'static str) {
    let mut working = nodes.to_vec();
    let groups: Vec<ProxyGroupSpec> = template
        .and_then(|t| serde_json::from_value(t.proxy_groups.clone()).ok())
        .unwrap_or_else(|| {
            vec![ProxyGroupSpec {
                name: "🚀 节点选择".into(),
                group_type: "select".into(),
                include_all: true,
                filter_regex: String::new(),
                extra_proxies: vec!["DIRECT".into()],
                dialer_proxy: None,
                url: None,
                interval: None,
            }]
        });

    if let Some(tpl) = template {
        if let Ok(rules) = serde_json::from_value::<Vec<RenameRule>>(tpl.rename_rules.clone()) {
            apply_rename_rules(&mut working, &rules);
        }
    }

    // Apply client-side dialer-proxy chaining overrides if any group specifies a chain
    for g in &groups {
        if let Some(dp) = g.dialer_proxy.as_ref().filter(|s| !s.trim().is_empty()) {
            let re = if g.filter_regex.is_empty() {
                None
            } else {
                Regex::new(&g.filter_regex).ok()
            };
            for n in &mut working {
                if n.name != *dp && (re.as_ref().map(|r| r.is_match(&n.name)).unwrap_or(g.include_all)) {
                    n.dialer_proxy = Some(dp.clone());
                }
            }
        }
    }

    match client {
        "mihomo" | "clash" | "stash" | "egern" => (
            render_mihomo_yaml(&working, template, &groups, rule_providers, sub_base_url),
            "text/yaml; charset=utf-8",
        ),
        "sing-box" | "singbox" => (
            render_singbox_json(&working, template, &groups, rule_providers, sub_base_url),
            "application/json; charset=utf-8",
        ),
        "surge" | "surfboard" => (render_surge_ini(&working, &groups), "text/plain; charset=utf-8"),
        "loon" => (render_loon_conf(&working, &groups), "text/plain; charset=utf-8"),
        "quanx" | "quantumult-x" | "qx" => {
            (render_quanx_conf(&working), "text/plain; charset=utf-8")
        }
        _ => (render_base64_uris(&working), "text/plain; charset=utf-8"),
    }
}

fn render_mihomo_yaml(
    nodes: &[ProxyNode],
    template: Option<&SubTemplateRow>,
    groups: &[ProxyGroupSpec],
    rule_providers: &[RuleProviderRow],
    sub_base_url: &str,
) -> String {
    let mut root: serde_yaml::Mapping = template
        .and_then(|t| serde_yaml::from_str::<serde_yaml::Mapping>(&t.template_body).ok())
        .unwrap_or_default();

    let mut proxy_values: Vec<serde_yaml::Value> = Vec::new();
    let mut supported_nodes: Vec<&ProxyNode> = Vec::new();
    for n in nodes {
        if let Some(val) = node_to_mihomo_yaml(n) {
            proxy_values.push(val);
            supported_nodes.push(n);
        }
    }
    root.insert(
        serde_yaml::Value::String("proxies".into()),
        serde_yaml::Value::Sequence(proxy_values),
    );

    let mut group_vals = Vec::new();
    for g in groups {
        let mut gm = serde_yaml::Mapping::new();
        gm.insert("name".into(), g.name.clone().into());
        gm.insert("type".into(), g.group_type.clone().into());

        let re = if g.filter_regex.is_empty() {
            None
        } else {
            Regex::new(&g.filter_regex).ok()
        };
        let mut member_names: Vec<serde_yaml::Value> = g
            .extra_proxies
            .iter()
            .map(|s| serde_yaml::Value::String(s.clone()))
            .collect();
        for n in &supported_nodes {
            if is_notice_node(n) && g.group_type != "select" {
                continue;
            }
            let matched = if let Some(r) = &re {
                r.is_match(&n.name)
            } else {
                g.include_all
            };
            if matched {
                member_names.push(serde_yaml::Value::String(n.name.clone()));
            }
        }
        if member_names.is_empty() {
            member_names.push(serde_yaml::Value::String("DIRECT".into()));
        }
        gm.insert("proxies".into(), serde_yaml::Value::Sequence(member_names));
        if matches!(g.group_type.as_str(), "url-test" | "fallback" | "load-balance") {
            gm.insert(
                "url".into(),
                g.url
                    .clone()
                    .unwrap_or_else(|| "https://www.gstatic.com/generate_204".into())
                    .into(),
            );
            gm.insert("interval".into(), g.interval.unwrap_or(300).into());
        }
        group_vals.push(serde_yaml::Value::Mapping(gm));
    }
    root.insert(
        serde_yaml::Value::String("proxy-groups".into()),
        serde_yaml::Value::Sequence(group_vals),
    );

    // Inject locally-hosted rule-providers if any
    if !rule_providers.is_empty() {
        let mut rp_map = serde_yaml::Mapping::new();
        let base = sub_base_url.trim_end_matches('/');
        for rp in rule_providers {
            let mut item = serde_yaml::Mapping::new();
            item.insert("type".into(), "http".into());
            item.insert("behavior".into(), rp.behavior.clone().into());
            item.insert("format".into(), rp.format.clone().into());
            let url = if base.is_empty() {
                format!("/rules/{}", rp.name)
            } else {
                format!("{base}/rules/{}", rp.name)
            };
            item.insert("url".into(), url.into());
            item.insert("path".into(), format!("./ruleset/{}.{}", rp.name, rp.format).into());
            item.insert("interval".into(), 86400.into());
            rp_map.insert(rp.name.clone().into(), serde_yaml::Value::Mapping(item));
        }
        root.insert(
            serde_yaml::Value::String("rule-providers".into()),
            serde_yaml::Value::Mapping(rp_map),
        );
    }

    serde_yaml::to_string(&serde_yaml::Value::Mapping(root)).unwrap_or_default()
}

fn node_to_mihomo_yaml(n: &ProxyNode) -> Option<serde_yaml::Value> {
    let mut m = serde_yaml::Mapping::new();
    m.insert("name".into(), n.name.clone().into());
    m.insert("server".into(), n.server.clone().into());
    m.insert("port".into(), (n.port as u64).into());
    m.insert("udp".into(), true.into());

    match n.protocol.as_str() {
        "vless" | "vless-reality" | "vless-ws" | "vless-grpc" => {
            if n.network == "xhttp" {
                return None;
            }
            m.insert("type".into(), "vless".into());
            m.insert("uuid".into(), n.uuid.clone().into());
            if !n.flow.is_empty() {
                m.insert("flow".into(), n.flow.clone().into());
            }
            m.insert("tls".into(), n.tls.into());
            if !n.sni.is_empty() {
                m.insert("servername".into(), n.sni.clone().into());
            }
            if !n.reality_public_key.is_empty() {
                let mut ro = serde_yaml::Mapping::new();
                ro.insert("public-key".into(), n.reality_public_key.clone().into());
                ro.insert("short-id".into(), n.reality_short_id.clone().into());
                m.insert("reality-opts".into(), serde_yaml::Value::Mapping(ro));
                m.insert("client-fingerprint".into(), "chrome".into());
            }
            let net = if n.protocol == "vless-ws" {
                "ws"
            } else if n.protocol == "vless-grpc" {
                "grpc"
            } else {
                n.network.as_str()
            };
            if net == "ws" {
                m.insert("network".into(), "ws".into());
                let mut ws = serde_yaml::Mapping::new();
                let path = if n.ws_path.is_empty() { "/" } else { n.ws_path.as_str() };
                ws.insert("path".into(), path.into());
                m.insert("ws-opts".into(), serde_yaml::Value::Mapping(ws));
            } else if net == "grpc" {
                m.insert("network".into(), "grpc".into());
                let mut grpc = serde_yaml::Mapping::new();
                let svc = n.ws_path.trim_start_matches('/');
                if !svc.is_empty() {
                    grpc.insert("grpc-service-name".into(), svc.into());
                }
                m.insert("grpc-opts".into(), serde_yaml::Value::Mapping(grpc));
            }
        }
        "hy2" | "hysteria2" => {
            m.insert("type".into(), "hysteria2".into());
            m.insert("password".into(), n.password.clone().into());
            if !n.sni.is_empty() {
                m.insert("sni".into(), n.sni.clone().into());
            }
            if n.skip_cert_verify {
                m.insert("skip-cert-verify".into(), true.into());
            }
            if !n.obfs_password.is_empty() {
                m.insert("obfs".into(), "salamander".into());
                m.insert("obfs-password".into(), n.obfs_password.clone().into());
            }
        }
        "tuic" => {
            m.insert("type".into(), "tuic".into());
            m.insert("uuid".into(), n.uuid.clone().into());
            m.insert("password".into(), n.password.clone().into());
            if !n.sni.is_empty() {
                m.insert("sni".into(), n.sni.clone().into());
            }
            if n.skip_cert_verify {
                m.insert("skip-cert-verify".into(), true.into());
            }
            m.insert("congestion-controller".into(), "bbr".into());
        }
        "ss" | "ss2022" | "shadowsocks" => {
            m.insert("type".into(), "ss".into());
            m.insert("cipher".into(), n.method.clone().into());
            m.insert("password".into(), n.password.clone().into());
        }
        "trojan" => {
            m.insert("type".into(), "trojan".into());
            m.insert("password".into(), n.password.clone().into());
            if !n.sni.is_empty() {
                m.insert("sni".into(), n.sni.clone().into());
            }
            if n.skip_cert_verify {
                m.insert("skip-cert-verify".into(), true.into());
            }
        }
        "anytls" => {
            m.insert("type".into(), "anytls".into());
            m.insert("password".into(), n.password.clone().into());
            if !n.sni.is_empty() {
                m.insert("sni".into(), n.sni.clone().into());
            }
            if n.skip_cert_verify {
                m.insert("skip-cert-verify".into(), true.into());
            }
            m.insert("client-fingerprint".into(), "chrome".into());
        }
        "vmess" => {
            m.insert("type".into(), "vmess".into());
            m.insert("uuid".into(), n.uuid.clone().into());
            m.insert("alterId".into(), 0.into());
            m.insert("cipher".into(), "auto".into());
            m.insert("tls".into(), n.tls.into());
            if !n.sni.is_empty() {
                m.insert("servername".into(), n.sni.clone().into());
            }
        }
        "snell" => {
            m.insert("type".into(), "snell".into());
            m.insert("psk".into(), n.password.clone().into());
            m.insert("version".into(), 4.into());
        }
        "http" | "https" => {
            m.insert("type".into(), "http".into());
            if !n.username.is_empty() {
                m.insert("username".into(), n.username.clone().into());
            }
            if !n.password.is_empty() {
                m.insert("password".into(), n.password.clone().into());
            }
            if n.protocol == "https" || n.tls {
                m.insert("tls".into(), true.into());
                if !n.sni.is_empty() {
                    m.insert("sni".into(), n.sni.clone().into());
                }
                if n.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), true.into());
                }
            }
        }
        "socks" | "socks5" => {
            m.insert("type".into(), "socks5".into());
            if !n.username.is_empty() {
                m.insert("username".into(), n.username.clone().into());
            }
            if !n.password.is_empty() {
                m.insert("password".into(), n.password.clone().into());
            }
            if n.tls {
                m.insert("tls".into(), true.into());
                if !n.sni.is_empty() {
                    m.insert("sni".into(), n.sni.clone().into());
                }
                if n.skip_cert_verify {
                    m.insert("skip-cert-verify".into(), true.into());
                }
            }
        }
        "wireguard" => {
            m.insert("type".into(), "wireguard".into());
            if let Some(ip) = n.extra.get("ip").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                m.insert("ip".into(), ip.split('/').next().unwrap_or(ip).into());
            }
            if let Some(ipv6) = n.extra.get("ipv6").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                m.insert("ipv6".into(), ipv6.split('/').next().unwrap_or(ipv6).into());
            }
            if let Some(pk) = n.extra.get("private_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                m.insert("private-key".into(), pk.into());
            }
            if let Some(pubk) = n.extra.get("peer_public_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                m.insert("public-key".into(), pubk.into());
            }
            if let Some(psk) = n.extra.get("preshared_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                m.insert("preshared-key".into(), psk.into());
            }
            if let Some(mtu) = n.extra.get("mtu").and_then(|v| v.as_u64()) {
                m.insert("mtu".into(), mtu.into());
            }
        }
        _ => return None,
    }

    if let Some(dp) = &n.dialer_proxy {
        m.insert("dialer-proxy".into(), dp.clone().into());
    }
    Some(serde_yaml::Value::Mapping(m))
}

fn render_singbox_json(
    nodes: &[ProxyNode],
    template: Option<&SubTemplateRow>,
    groups: &[ProxyGroupSpec],
    rule_providers: &[RuleProviderRow],
    sub_base_url: &str,
) -> String {
    let mut root: Value = template
        .and_then(|t| serde_json::from_str::<Value>(&t.template_body).ok())
        .unwrap_or_else(|| json!({ "log": { "level": "info" }, "outbounds": [] }));

    let mut proxy_outbounds: Vec<Value> = Vec::new();
    let mut supported_nodes: Vec<&ProxyNode> = Vec::new();
    for n in nodes {
        if let Some(ob) = node_to_singbox_outbound(n) {
            proxy_outbounds.push(ob);
            supported_nodes.push(n);
        }
    }

    let mut outbounds: Vec<Value> = Vec::new();
    for g in groups {
        let re = if g.filter_regex.is_empty() {
            None
        } else {
            Regex::new(&g.filter_regex).ok()
        };
        let mut members: Vec<String> = g.extra_proxies.clone();
        for n in &supported_nodes {
            if is_notice_node(n) && g.group_type != "select" {
                continue;
            }
            let matched = if let Some(r) = &re {
                r.is_match(&n.name)
            } else {
                g.include_all
            };
            if matched {
                members.push(n.name.clone());
            }
        }
        if members.is_empty() {
            members.push("DIRECT".into());
        }
        let sb_type = if g.group_type == "url-test" { "urltest" } else { "selector" };
        outbounds.push(json!({
            "type": sb_type,
            "tag": g.name,
            "outbounds": members
        }));
    }

    outbounds.extend(proxy_outbounds);
    outbounds.push(json!({ "type": "direct", "tag": "DIRECT" }));
    outbounds.push(json!({ "type": "block", "tag": "BLOCK" }));

    root["outbounds"] = Value::Array(outbounds);

    if !rule_providers.is_empty() {
        let base = sub_base_url.trim_end_matches('/');
        let rsets: Vec<Value> = rule_providers
            .iter()
            .filter(|r| r.format == "srs")
            .map(|r| {
                let url = if base.is_empty() {
                    format!("/rules/{}", r.name)
                } else {
                    format!("{base}/rules/{}", r.name)
                };
                json!({
                    "tag": r.name,
                    "type": "remote",
                    "format": "binary",
                    "url": url,
                    "download_detour": "DIRECT"
                })
            })
            .collect();
        if !rsets.is_empty() {
            root["route"]["rule_set"] = Value::Array(rsets);
        }
    }

    serde_json::to_string_pretty(&root).unwrap_or_default()
}

fn node_to_singbox_outbound(n: &ProxyNode) -> Option<Value> {
    let mut ob = match n.protocol.as_str() {
        "vless" | "vless-reality" | "vless-ws" | "vless-grpc" => {
            if n.network == "xhttp" {
                return None;
            }
            let mut tls = json!({
                "enabled": n.tls,
                "server_name": n.sni,
                "insecure": n.skip_cert_verify,
                "utls": { "enabled": true, "fingerprint": "chrome" }
            });
            if !n.reality_public_key.is_empty() {
                tls["reality"] = json!({
                    "enabled": true,
                    "public_key": n.reality_public_key,
                    "short_id": n.reality_short_id
                });
            }
            let mut base = json!({
                "type": "vless",
                "tag": n.name,
                "server": n.server,
                "server_port": n.port,
                "uuid": n.uuid,
                "flow": n.flow,
                "tls": tls
            });
            let net = if n.protocol == "vless-ws" {
                "ws"
            } else if n.protocol == "vless-grpc" {
                "grpc"
            } else {
                n.network.as_str()
            };
            if net == "ws" {
                let path = if n.ws_path.is_empty() { "/" } else { n.ws_path.as_str() };
                base["transport"] = json!({ "type": "ws", "path": path });
            } else if net == "grpc" {
                base["transport"] = json!({ "type": "grpc", "service_name": n.ws_path.trim_start_matches('/') });
            }
            base
        }
        "hy2" | "hysteria2" => json!({
            "type": "hysteria2",
            "tag": n.name,
            "server": n.server,
            "server_port": n.port,
            "password": n.password,
            "tls": { "enabled": true, "server_name": n.sni, "insecure": n.skip_cert_verify }
        }),
        "tuic" => json!({
            "type": "tuic",
            "tag": n.name,
            "server": n.server,
            "server_port": n.port,
            "uuid": n.uuid,
            "password": n.password,
            "congestion_control": "bbr",
            "tls": { "enabled": true, "server_name": n.sni, "insecure": n.skip_cert_verify }
        }),
        "ss" | "ss2022" | "shadowsocks" => json!({
            "type": "shadowsocks",
            "tag": n.name,
            "server": n.server,
            "server_port": n.port,
            "method": n.method,
            "password": n.password
        }),
        "trojan" => json!({
            "type": "trojan",
            "tag": n.name,
            "server": n.server,
            "server_port": n.port,
            "password": n.password,
            "tls": { "enabled": true, "server_name": n.sni, "insecure": n.skip_cert_verify }
        }),
        "anytls" => json!({
            "type": "anytls",
            "tag": n.name,
            "server": n.server,
            "server_port": n.port,
            "password": n.password,
            "tls": { "enabled": true, "server_name": n.sni, "insecure": n.skip_cert_verify }
        }),
        "vmess" => {
            let mut base = json!({
                "type": "vmess",
                "tag": n.name,
                "server": n.server,
                "server_port": n.port,
                "uuid": n.uuid
            });
            if n.tls {
                base["tls"] = json!({ "enabled": true, "server_name": n.sni, "insecure": n.skip_cert_verify });
            }
            if n.network == "ws" {
                let path = if n.ws_path.is_empty() { "/" } else { n.ws_path.as_str() };
                base["transport"] = json!({ "type": "ws", "path": path });
            } else if n.network == "grpc" {
                base["transport"] = json!({ "type": "grpc", "service_name": n.ws_path.trim_start_matches('/') });
            }
            base
        }
        "http" | "https" => {
            let mut base = json!({
                "type": "http",
                "tag": n.name,
                "server": n.server,
                "server_port": n.port
            });
            if !n.username.is_empty() {
                base["username"] = Value::String(n.username.clone());
                base["password"] = Value::String(n.password.clone());
            }
            if n.protocol == "https" || n.tls {
                let mut tls = json!({ "enabled": true, "insecure": n.skip_cert_verify });
                if !n.sni.is_empty() {
                    tls["server_name"] = Value::String(n.sni.clone());
                }
                base["tls"] = tls;
            }
            base
        }
        "socks" | "socks5" => {
            let mut base = json!({
                "type": "socks",
                "tag": n.name,
                "server": n.server,
                "server_port": n.port,
                "version": "5"
            });
            if !n.username.is_empty() {
                base["username"] = Value::String(n.username.clone());
                base["password"] = Value::String(n.password.clone());
            }
            base
        }
        "wireguard" => {
            let mut local_addr = Vec::new();
            if let Some(ip) = n.extra.get("ip").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                local_addr.push(if ip.contains('/') { ip.to_string() } else { format!("{ip}/32") });
            }
            if let Some(ipv6) = n.extra.get("ipv6").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                local_addr.push(if ipv6.contains('/') { ipv6.to_string() } else { format!("{ipv6}/128") });
            }
            if local_addr.is_empty() {
                local_addr.push("172.16.0.2/32".into());
            }
            let mut base = json!({
                "type": "wireguard",
                "tag": n.name,
                "server": n.server,
                "server_port": n.port,
                "local_address": local_addr,
                "private_key": n.extra.get("private_key").and_then(|v| v.as_str()).unwrap_or(""),
                "peer_public_key": n.extra.get("peer_public_key").and_then(|v| v.as_str()).unwrap_or("")
            });
            if let Some(psk) = n.extra.get("preshared_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                base["pre_shared_key"] = Value::String(psk.to_string());
            }
            if let Some(mtu) = n.extra.get("mtu").and_then(|v| v.as_u64()) {
                base["mtu"] = json!(mtu);
            }
            base
        }
        _ => return None,
    };
    if let Some(dp) = &n.dialer_proxy {
        ob["detour"] = Value::String(dp.clone());
    }
    Some(ob)
}

fn render_surge_ini(nodes: &[ProxyNode], groups: &[ProxyGroupSpec]) -> String {
    let mut lines = vec!["[Proxy]".to_string(), "DIRECT = direct".to_string()];
    let mut names = Vec::new();
    for n in nodes {
        let line = match n.protocol.as_str() {
            "trojan" => format!(
                "{} = trojan, {}, {}, password={}, sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.password, n.sni, n.skip_cert_verify
            ),
            "ss" | "ss2022" | "shadowsocks" => format!(
                "{} = ss, {}, {}, encrypt-method={}, password={}",
                n.name, n.server, n.port, n.method, n.password
            ),
            "hy2" | "hysteria2" => format!(
                "{} = hysteria2, {}, {}, password={}, sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.password, n.sni, n.skip_cert_verify
            ),
            "snell" => format!(
                "{} = snell, {}, {}, psk={}, version=4",
                n.name, n.server, n.port, n.password
            ),
            "http" => {
                if n.username.is_empty() && n.password.is_empty() {
                    format!("{} = http, {}, {}", n.name, n.server, n.port)
                } else {
                    format!(
                        "{} = http, {}, {}, {}, {}",
                        n.name, n.server, n.port, n.username, n.password
                    )
                }
            }
            "https" => {
                if n.username.is_empty() && n.password.is_empty() {
                    format!(
                        "{} = https, {}, {}, sni={}, skip-cert-verify={}",
                        n.name, n.server, n.port, n.sni, n.skip_cert_verify
                    )
                } else {
                    format!(
                        "{} = https, {}, {}, {}, {}, sni={}, skip-cert-verify={}",
                        n.name, n.server, n.port, n.username, n.password, n.sni, n.skip_cert_verify
                    )
                }
            }
            "socks" | "socks5" => {
                let kind = if n.tls { "socks5-tls" } else { "socks5" };
                if n.username.is_empty() && n.password.is_empty() {
                    format!("{} = {}, {}, {}", n.name, kind, n.server, n.port)
                } else {
                    format!(
                        "{} = {}, {}, {}, {}, {}",
                        n.name, kind, n.server, n.port, n.username, n.password
                    )
                }
            }
            _ => continue,
        };
        names.push(n.name.clone());
        lines.push(line);
    }
    lines.push("\n[Proxy Group]".to_string());
    let joined = if names.is_empty() {
        "DIRECT".to_string()
    } else {
        names.join(", ")
    };
    for g in groups {
        lines.push(format!("{} = {}, {}", g.name, g.group_type, joined));
    }
    lines.push("\n[Rule]\nFINAL,DIRECT".to_string());
    lines.join("\n")
}

fn render_loon_conf(nodes: &[ProxyNode], groups: &[ProxyGroupSpec]) -> String {
    let mut lines = vec!["[Proxy]".to_string()];
    let mut names = Vec::new();
    for n in nodes {
        let line = match n.protocol.as_str() {
            "vless" | "vless-reality" => {
                if !n.reality_public_key.is_empty() {
                    format!(
                        "{} = VLESS, {}, {}, {}, transport=tcp, over-tls=true, reality=true, public-key=\"{}\", short-id=\"{}\", sni={}",
                        n.name, n.server, n.port, n.uuid, n.reality_public_key, n.reality_short_id, n.sni
                    )
                } else {
                    format!(
                        "{} = VLESS, {}, {}, {}, transport={}, over-tls={}, sni={}, skip-cert-verify={}",
                        n.name, n.server, n.port, n.uuid,
                        if n.network.is_empty() { "tcp" } else { &n.network },
                        n.tls, n.sni, n.skip_cert_verify
                    )
                }
            }
            "trojan" => format!(
                "{} = Trojan, {}, {}, password={}, sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.password, n.sni, n.skip_cert_verify
            ),
            "ss" | "ss2022" | "shadowsocks" => format!(
                "{} = Shadowsocks, {}, {}, {}, \"{}\"",
                n.name, n.server, n.port, n.method, n.password
            ),
            "hy2" | "hysteria2" => format!(
                "{} = Hysteria2, {}, {}, password=\"{}\", sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.password, n.sni, n.skip_cert_verify
            ),
            "vmess" => format!(
                "{} = vmess, {}, {}, chacha20-poly1305, \"{}\", over-tls={}, sni={}",
                n.name, n.server, n.port, n.uuid, n.tls, n.sni
            ),
            "http" => format!(
                "{} = http, {}, {}, {}, {}",
                n.name, n.server, n.port, n.username, n.password
            ),
            "https" => format!(
                "{} = https, {}, {}, {}, {}, sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.username, n.password, n.sni, n.skip_cert_verify
            ),
            "socks" | "socks5" => format!(
                "{} = socks5, {}, {}, {}, {}, over-tls={}, sni={}, skip-cert-verify={}",
                n.name, n.server, n.port, n.username, n.password, n.tls, n.sni, n.skip_cert_verify
            ),
            _ => continue,
        };
        names.push(n.name.clone());
        lines.push(line);
    }
    lines.push("\n[Proxy Group]".to_string());
    let joined = if names.is_empty() {
        "DIRECT".to_string()
    } else {
        names.join(", ")
    };
    for g in groups {
        let gtype = match g.group_type.as_str() {
            "url-test" => "url-test",
            "fallback" => "fallback",
            "load-balance" => "load-balance",
            _ => "select",
        };
        lines.push(format!("{} = {}, {}", g.name, gtype, joined));
    }
    lines.push("\n[Rule]\nFINAL,DIRECT".to_string());
    lines.join("\n")
}

fn render_quanx_conf(nodes: &[ProxyNode]) -> String {
    let mut lines = vec!["[server_local]".to_string()];
    for n in nodes {
        let line = match n.protocol.as_str() {
            "vless" | "vless-reality" => format!(
                "vless={}:{}, method=none, password={}, obfs={}, sni={}, fast-open=false, udp-relay=true, tag={}",
                n.server,
                n.port,
                n.uuid,
                if n.tls { "over-tls" } else { "none" },
                n.sni,
                n.name
            ),
            "trojan" => format!(
                "trojan={}:{}, password={}, over-tls=true, tls-host={}, tls-verification={}, fast-open=false, udp-relay=true, tag={}",
                n.server, n.port, n.password, n.sni, !n.skip_cert_verify, n.name
            ),
            "ss" | "ss2022" | "shadowsocks" => format!(
                "shadowsocks={}:{}, method={}, password={}, fast-open=false, udp-relay=true, tag={}",
                n.server, n.port, n.method, n.password, n.name
            ),
            "vmess" => format!(
                "vmess={}:{}, method=chacha20-poly1305, password={}, obfs={}, obfs-host={}, fast-open=false, udp-relay=true, tag={}",
                n.server,
                n.port,
                n.uuid,
                if n.tls { "wss" } else { "ws" },
                n.sni,
                n.name
            ),
            "http" | "https" => format!(
                "http={}:{}, username={}, password={}, over-tls={}, tls-host={}, tls-verification={}, fast-open=false, udp-relay=false, tag={}",
                n.server,
                n.port,
                n.username,
                n.password,
                n.protocol == "https" || n.tls,
                n.sni,
                !n.skip_cert_verify,
                n.name
            ),
            "socks" | "socks5" => format!(
                "socks5={}:{}, username={}, password={}, over-tls={}, tls-host={}, tls-verification={}, fast-open=false, udp-relay=true, tag={}",
                n.server,
                n.port,
                n.username,
                n.password,
                n.tls,
                n.sni,
                !n.skip_cert_verify,
                n.name
            ),
            _ => continue,
        };
        lines.push(line);
    }
    lines.join("\n")
}

pub fn node_to_share_uri(n: &ProxyNode) -> Option<String> {
    let enc_name = url_encode(&n.name);
    match n.protocol.as_str() {
        "vless" | "vless-reality" | "vless-xhttp" | "vless-ws" | "vless-grpc" => {
            let mut params = vec![format!("type={}", if n.network.is_empty() { "tcp" } else { &n.network })];
            if !n.reality_public_key.is_empty() {
                params.push("security=reality".into());
                params.push(format!("pbk={}", n.reality_public_key));
                params.push(format!("sid={}", n.reality_short_id));
                params.push("fp=chrome".into());
            } else if n.tls {
                params.push("security=tls".into());
            }
            if !n.sni.is_empty() {
                params.push(format!("sni={}", n.sni));
            }
            if !n.flow.is_empty() {
                params.push(format!("flow={}", n.flow));
            }
            if !n.ws_path.is_empty() {
                params.push(format!("path={}", url_encode(&n.ws_path)));
            }
            Some(format!("vless://{}@{}:{}?{}#{}", n.uuid, n.server, n.port, params.join("&"), enc_name))
        }
        "hy2" | "hysteria2" => {
            let mut params = Vec::new();
            if !n.sni.is_empty() {
                params.push(format!("sni={}", n.sni));
            }
            if n.skip_cert_verify {
                params.push("insecure=1".into());
            }
            if !n.obfs_password.is_empty() {
                params.push("obfs=salamander".into());
                params.push(format!("obfs-password={}", url_encode(&n.obfs_password)));
            }
            if let Some(mport) = n.extra.get("port_range").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                params.push(format!("mport={mport}"));
            }
            let qs = if params.is_empty() { String::new() } else { format!("?{}", params.join("&")) };
            Some(format!("hysteria2://{}@{}:{}{}#{}", url_encode(&n.password), n.server, n.port, qs, enc_name))
        }
        "naive" => {
            let naive_user = n
                .extra
                .get("naive_user")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&n.name);
            Some(format!(
                "naive+https://{}:{}@{}:{}#{}",
                url_encode(naive_user),
                url_encode(&n.password),
                n.server,
                n.port,
                enc_name
            ))
        }
        "tuic" => Some(format!(
            "tuic://{}:{}@{}:{}?congestion_control=bbr&sni={}#{}",
            n.uuid, url_encode(&n.password), n.server, n.port, n.sni, enc_name
        )),
        "trojan" => Some(format!(
            "trojan://{}@{}:{}?sni={}#{}",
            url_encode(&n.password), n.server, n.port, n.sni, enc_name
        )),
        "anytls" => Some(format!(
            "anytls://{}@{}:{}?sni={}#{}",
            url_encode(&n.password), n.server, n.port, n.sni, enc_name
        )),
        "ss" | "ss2022" | "shadowsocks" => {
            let cred = B64.encode(format!("{}:{}", n.method, n.password));
            Some(format!("ss://{}@{}:{}#{}", cred, n.server, n.port, enc_name))
        }
        "http" | "https" => {
            let scheme = if n.protocol == "https" || n.tls { "https" } else { "http" };
            let auth = if n.username.is_empty() && n.password.is_empty() {
                String::new()
            } else {
                format!("{}:{}@", url_encode(&n.username), url_encode(&n.password))
            };
            let mut params = Vec::new();
            if !n.sni.is_empty() {
                params.push(format!("sni={}", url_encode(&n.sni)));
            }
            if n.skip_cert_verify {
                params.push("insecure=1".into());
            }
            let qs = if params.is_empty() {
                String::new()
            } else {
                format!("?{}", params.join("&"))
            };
            Some(format!("{scheme}://{auth}{}:{}{qs}#{enc_name}", n.server, n.port))
        }
        "socks" | "socks5" => {
            let auth = if n.username.is_empty() && n.password.is_empty() {
                String::new()
            } else {
                format!("{}:{}@", url_encode(&n.username), url_encode(&n.password))
            };
            let mut params = Vec::new();
            if n.tls {
                params.push("tls=1".into());
            }
            if !n.sni.is_empty() {
                params.push(format!("sni={}", url_encode(&n.sni)));
            }
            if n.skip_cert_verify {
                params.push("insecure=1".into());
            }
            let qs = if params.is_empty() {
                String::new()
            } else {
                format!("?{}", params.join("&"))
            };
            Some(format!("socks5://{auth}{}:{}{qs}#{enc_name}", n.server, n.port))
        }
        "wireguard" => {
            let priv_key = n.extra.get("private_key").and_then(|v| v.as_str()).unwrap_or("");
            let pub_key = n.extra.get("peer_public_key").and_then(|v| v.as_str()).unwrap_or("");
            let mut params = Vec::new();
            if !pub_key.is_empty() {
                params.push(format!("publickey={}", url_encode(pub_key)));
            }
            let mut addrs = Vec::new();
            if let Some(ip) = n.extra.get("ip").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                addrs.push(ip.to_string());
            }
            if let Some(ipv6) = n.extra.get("ipv6").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                addrs.push(ipv6.to_string());
            }
            if !addrs.is_empty() {
                params.push(format!("address={}", url_encode(&addrs.join(","))));
            }
            if let Some(psk) = n.extra.get("preshared_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                params.push(format!("presharedkey={}", url_encode(psk)));
            }
            if let Some(mtu) = n.extra.get("mtu").and_then(|v| v.as_u64()) {
                params.push(format!("mtu={mtu}"));
            }
            let qs = if params.is_empty() {
                String::new()
            } else {
                format!("?{}", params.join("&"))
            };
            Some(format!("wg://{}@{}:{}{qs}#{enc_name}", url_encode(priv_key), n.server, n.port))
        }
        _ => None,
    }
}

fn render_base64_uris(nodes: &[ProxyNode]) -> String {
    let uris: Vec<String> = nodes.iter().filter_map(node_to_share_uri).collect();
    B64.encode(uris.join("\n"))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}
