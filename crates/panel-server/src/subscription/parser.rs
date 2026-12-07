use base64::{engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD}, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

/// Normalized proxy node representation shared by panel-generated inbounds and
/// imported external sources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyNode {
    pub name: String,
    pub protocol: String, // vless | vmess | trojan | ss | hysteria2 | tuic | anytls | snell | http | https | socks5 | wireguard
    pub server: String,
    pub port: u16,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub flow: String,
    #[serde(default)]
    pub network: String,
    #[serde(default)]
    pub tls: bool,
    #[serde(default)]
    pub sni: String,
    #[serde(default)]
    pub skip_cert_verify: bool,
    #[serde(default)]
    pub reality_public_key: String,
    #[serde(default)]
    pub reality_short_id: String,
    #[serde(default)]
    pub ws_path: String,
    #[serde(default)]
    pub alpn: Vec<String>,
    #[serde(default)]
    pub up_mbps: Option<u64>,
    #[serde(default)]
    pub down_mbps: Option<u64>,
    #[serde(default)]
    pub obfs: String,
    #[serde(default)]
    pub obfs_password: String,
    /// Optional client-side chaining target (`dialer-proxy` / `detour`)
    #[serde(default)]
    pub dialer_proxy: Option<String>,
    /// Extra protocol-specific options
    #[serde(default)]
    pub extra: Value,
}

/// Removes control characters and newlines to prevent YAML/INI/XSS injection.
pub fn sanitize_node_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty() {
        "Unnamed-Node".into()
    } else {
        cleaned.chars().take(96).collect()
    }
}

fn decode_b64_any(s: &str) -> Option<Vec<u8>> {
    let trimmed = s.trim();
    STANDARD
        .decode(trimmed)
        .or_else(|_| URL_SAFE.decode(trimmed))
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .ok()
}

pub fn parse_external_content(raw: &str) -> Vec<ProxyNode> {
    let text = raw.trim();
    if text.is_empty() {
        return Vec::new();
    }

    // 1. Try WireGuard .conf INI format
    if text.contains("[Interface]") && text.contains("[Peer]") {
        if let Some(wg_node) = parse_wireguard_conf(text) {
            return vec![wg_node];
        }
    }

    // 2. Try Clash/Mihomo YAML (`proxies:` list)
    if text.contains("proxies:") {
        if let Ok(yaml_val) = serde_yaml::from_str::<serde_yaml::Value>(text) {
            if let Some(seq) = yaml_val.get("proxies").and_then(|v| v.as_sequence()) {
                let mut out = Vec::new();
                for item in seq {
                    if let Some(n) = parse_clash_proxy_map(item) {
                        out.push(n);
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
    }

    // 2. Try Base64-wrapped URI list or raw line-separated URIs
    let decoded_storage;
    let lines_src: &str = if !text.contains("://") {
        if let Some(bytes) = decode_b64_any(text) {
            if let Ok(s) = String::from_utf8(bytes) {
                decoded_storage = s;
                &decoded_storage
            } else {
                text
            }
        } else {
            text
        }
    } else {
        text
    };

    let mut nodes = Vec::new();
    for line in lines_src.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(n) = parse_share_uri(l) {
            nodes.push(n);
        }
    }
    nodes
}

fn parse_clash_proxy_map(v: &serde_yaml::Value) -> Option<ProxyNode> {
    let map = v.as_mapping()?;
    let get_str = |k: &str| {
        map.get(serde_yaml::Value::String(k.into()))
            .and_then(|x| x.as_str())
            .map(ToOwned::to_owned)
    };
    let name = sanitize_node_name(&get_str("name")?);
    let typ = get_str("type")?.to_ascii_lowercase();
    let server = get_str("server")?;
    let port = map
        .get(serde_yaml::Value::String("port".into()))
        .and_then(|x| x.as_u64())? as u16;

    let tls = map
        .get(serde_yaml::Value::String("tls".into()))
        .and_then(|x| x.as_bool())
        .unwrap_or(matches!(
            typ.as_str(),
            "trojan" | "hysteria2" | "hy2" | "tuic" | "anytls" | "https"
        ));
    let protocol = match typ.as_str() {
        "hy2" => "hysteria2".into(),
        "socks" | "socks5" => "socks5".into(),
        "http" if tls => "https".into(),
        "wg" => "wireguard".into(),
        other => other.to_string(),
    };
    let sni = get_str("sni")
        .or_else(|| get_str("servername"))
        .unwrap_or_default();

    let reality_opts = map.get(serde_yaml::Value::String("reality-opts".into()));
    let reality_pk = reality_opts
        .and_then(|r| r.get("public-key"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let reality_sid = reality_opts
        .and_then(|r| r.get("short-id"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let mut extra = json!({});
    if protocol == "wireguard" {
        let mut obj = serde_json::Map::new();
        if let Some(v) = get_str("private-key") {
            obj.insert("private_key".into(), Value::String(v));
        }
        if let Some(v) = get_str("public-key") {
            obj.insert("peer_public_key".into(), Value::String(v));
        }
        if let Some(v) = get_str("preshared-key") {
            obj.insert("preshared_key".into(), Value::String(v));
        }
        if let Some(v) = get_str("ip") {
            obj.insert("ip".into(), Value::String(v));
        }
        if let Some(v) = get_str("ipv6") {
            obj.insert("ipv6".into(), Value::String(v));
        }
        if let Some(mtu) = map.get(serde_yaml::Value::String("mtu".into())).and_then(|x| x.as_u64()) {
            obj.insert("mtu".into(), json!(mtu));
        }
        if let Some(res) = map.get(serde_yaml::Value::String("reserved".into())) {
            if let Ok(val) = serde_json::to_value(res) {
                obj.insert("reserved".into(), val);
            }
        }
        extra = Value::Object(obj);
    }

    Some(ProxyNode {
        name,
        protocol,
        server,
        port,
        uuid: get_str("uuid").unwrap_or_default(),
        username: get_str("username").unwrap_or_default(),
        password: get_str("password").unwrap_or_default(),
        method: get_str("cipher").unwrap_or_default(),
        flow: get_str("flow").unwrap_or_default(),
        network: get_str("network").unwrap_or_else(|| "tcp".into()),
        tls,
        sni,
        skip_cert_verify: map
            .get(serde_yaml::Value::String("skip-cert-verify".into()))
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        reality_public_key: reality_pk,
        reality_short_id: reality_sid,
        ws_path: map
            .get(serde_yaml::Value::String("ws-opts".into()))
            .and_then(|w| w.get("path"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        alpn: Vec::new(),
        up_mbps: None,
        down_mbps: None,
        obfs: get_str("obfs").unwrap_or_default(),
        obfs_password: get_str("obfs-password").unwrap_or_default(),
        dialer_proxy: get_str("dialer-proxy"),
        extra,
    })
}

pub fn parse_share_uri(uri: &str) -> Option<ProxyNode> {
    if let Some(b64) = uri.strip_prefix("vmess://") {
        let decoded = String::from_utf8(decode_b64_any(b64)?).ok()?;
        let v: Value = serde_json::from_str(&decoded).ok()?;
        let name = sanitize_node_name(v.get("ps").and_then(|x| x.as_str()).unwrap_or("VMess"));
        let server = v.get("add").and_then(|x| x.as_str())?.to_string();
        let port = v
            .get("port")
            .and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok()))? as u16;
        let uuid = v.get("id").and_then(|x| x.as_str())?.to_string();
        let tls = v.get("tls").and_then(|x| x.as_str()) == Some("tls");
        return Some(ProxyNode {
            name,
            protocol: "vmess".into(),
            server,
            port,
            uuid,
            username: String::new(),
            password: String::new(),
            method: "auto".into(),
            flow: String::new(),
            network: v.get("net").and_then(|x| x.as_str()).unwrap_or("tcp").into(),
            tls,
            sni: v.get("sni").and_then(|x| x.as_str()).unwrap_or("").into(),
            skip_cert_verify: false,
            reality_public_key: String::new(),
            reality_short_id: String::new(),
            ws_path: v.get("path").and_then(|x| x.as_str()).unwrap_or("").into(),
            alpn: Vec::new(),
            up_mbps: None,
            down_mbps: None,
            obfs: String::new(),
            obfs_password: String::new(),
            dialer_proxy: None,
            extra: json!({}),
        });
    }

    let url = Url::parse(uri).ok()?;
    let scheme = url.scheme().to_ascii_lowercase();
    let server = url.host_str()?.trim_matches(|c| c == '[' || c == ']').to_string();
    let port = url.port().unwrap_or(443);
    let raw_name = url
        .fragment()
        .map(|f| url_decode(f))
        .unwrap_or_else(|| format!("{server}:{port}"));
    let name = sanitize_node_name(&raw_name);
    let query: std::collections::HashMap<String, String> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    match scheme.as_str() {
        "vless" => {
            let uuid = url.username().to_string();
            let security = query.get("security").map(String::as_str).unwrap_or("");
            Some(ProxyNode {
                name,
                protocol: "vless".into(),
                server,
                port,
                uuid,
                username: String::new(),
                password: String::new(),
                method: String::new(),
                flow: query.get("flow").cloned().unwrap_or_default(),
                network: query.get("type").cloned().unwrap_or_else(|| "tcp".into()),
                tls: security == "tls" || security == "reality",
                sni: query.get("sni").cloned().unwrap_or_default(),
                skip_cert_verify: query.get("allowInsecure").map(|s| s == "1").unwrap_or(false),
                reality_public_key: query.get("pbk").cloned().unwrap_or_default(),
                reality_short_id: query.get("sid").cloned().unwrap_or_default(),
                ws_path: query.get("path").cloned().unwrap_or_default(),
                alpn: Vec::new(),
                up_mbps: None,
                down_mbps: None,
                obfs: String::new(),
                obfs_password: String::new(),
                dialer_proxy: None,
                extra: json!({}),
            })
        }
        "trojan" | "anytls" => Some(ProxyNode {
            name,
            protocol: scheme,
            server,
            port,
            uuid: String::new(),
            username: String::new(),
            password: url_decode(url.username()),
            method: String::new(),
            flow: String::new(),
            network: "tcp".into(),
            tls: true,
            sni: query.get("sni").cloned().unwrap_or_default(),
            skip_cert_verify: query.get("allowInsecure").map(|s| s == "1").unwrap_or(false),
            reality_public_key: String::new(),
            reality_short_id: String::new(),
            ws_path: String::new(),
            alpn: Vec::new(),
            up_mbps: None,
            down_mbps: None,
            obfs: String::new(),
            obfs_password: String::new(),
            dialer_proxy: None,
            extra: json!({}),
        }),
        "hy2" | "hysteria2" => Some(ProxyNode {
            name,
            protocol: "hysteria2".into(),
            server,
            port,
            uuid: String::new(),
            username: String::new(),
            password: url_decode(url.username()),
            method: String::new(),
            flow: String::new(),
            network: "udp".into(),
            tls: true,
            sni: query.get("sni").cloned().unwrap_or_default(),
            skip_cert_verify: query.get("insecure").map(|s| s == "1").unwrap_or(false),
            reality_public_key: String::new(),
            reality_short_id: String::new(),
            ws_path: String::new(),
            alpn: Vec::new(),
            up_mbps: None,
            down_mbps: None,
            obfs: query.get("obfs").cloned().unwrap_or_default(),
            obfs_password: query.get("obfs-password").cloned().unwrap_or_default(),
            dialer_proxy: None,
            extra: json!({}),
        }),
        "tuic" => Some(ProxyNode {
            name,
            protocol: "tuic".into(),
            server,
            port,
            uuid: url.username().to_string(),
            username: String::new(),
            password: url.password().map(url_decode).unwrap_or_default(),
            method: String::new(),
            flow: String::new(),
            network: "udp".into(),
            tls: true,
            sni: query.get("sni").cloned().unwrap_or_default(),
            skip_cert_verify: query.get("allow_insecure").map(|s| s == "1").unwrap_or(false),
            reality_public_key: String::new(),
            reality_short_id: String::new(),
            ws_path: String::new(),
            alpn: Vec::new(),
            up_mbps: None,
            down_mbps: None,
            obfs: String::new(),
            obfs_password: String::new(),
            dialer_proxy: None,
            extra: json!({}),
        }),
        "ss" => {
            let user_part = url.username();
            let (method, password) = if let Some(pw) = url.password() {
                (url_decode(user_part), url_decode(pw))
            } else if let Some(decoded) = decode_b64_any(user_part).and_then(|b| String::from_utf8(b).ok()) {
                let (m, p) = decoded.split_once(':')?;
                (m.to_string(), p.to_string())
            } else {
                return None;
            };
            Some(ProxyNode {
                name,
                protocol: "ss".into(),
                server,
                port,
                uuid: String::new(),
                username: String::new(),
                password,
                method,
                flow: String::new(),
                network: "tcp".into(),
                tls: false,
                sni: String::new(),
                skip_cert_verify: false,
                reality_public_key: String::new(),
                reality_short_id: String::new(),
                ws_path: String::new(),
                alpn: Vec::new(),
                up_mbps: None,
                down_mbps: None,
                obfs: String::new(),
                obfs_password: String::new(),
                dialer_proxy: None,
                extra: json!({}),
            })
        }
        "http" | "https" => {
            let http_port = url.port_or_known_default().unwrap_or(if scheme == "https" { 443 } else { 8080 });
            let http_name = url
                .fragment()
                .map(|f| url_decode(f))
                .unwrap_or_else(|| format!("{server}:{http_port}"));
            let is_tls = scheme == "https"
                || query
                    .get("tls")
                    .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
            let skip_cert = query
                .get("insecure")
                .or_else(|| query.get("allowInsecure"))
                .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            Some(ProxyNode {
                name: sanitize_node_name(&http_name),
                protocol: if is_tls { "https".into() } else { "http".into() },
                server,
                port: http_port,
                uuid: String::new(),
                username: url_decode(url.username()),
                password: url.password().map(url_decode).unwrap_or_default(),
                method: String::new(),
                flow: String::new(),
                network: "tcp".into(),
                tls: is_tls,
                sni: query.get("sni").cloned().unwrap_or_default(),
                skip_cert_verify: skip_cert,
                reality_public_key: String::new(),
                reality_short_id: String::new(),
                ws_path: String::new(),
                alpn: Vec::new(),
                up_mbps: None,
                down_mbps: None,
                obfs: String::new(),
                obfs_password: String::new(),
                dialer_proxy: None,
                extra: json!({}),
            })
        }
        "socks" | "socks5" | "socks5+tls" => {
            let socks_port = url.port().unwrap_or(1080);
            let socks_name = url
                .fragment()
                .map(|f| url_decode(f))
                .unwrap_or_else(|| format!("{server}:{socks_port}"));
            let (username, password) = if let Some(pw) = url.password() {
                (url_decode(url.username()), url_decode(pw))
            } else if !url.username().is_empty() {
                if let Some((u, p)) = decode_b64_any(url.username())
                    .and_then(|b| String::from_utf8(b).ok())
                    .and_then(|s| s.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())))
                {
                    (u, p)
                } else {
                    (url_decode(url.username()), String::new())
                }
            } else {
                (String::new(), String::new())
            };
            let is_tls = scheme == "socks5+tls"
                || query
                    .get("tls")
                    .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
            let skip_cert = query
                .get("insecure")
                .or_else(|| query.get("allowInsecure"))
                .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            Some(ProxyNode {
                name: sanitize_node_name(&socks_name),
                protocol: "socks5".into(),
                server,
                port: socks_port,
                uuid: String::new(),
                username,
                password,
                method: String::new(),
                flow: String::new(),
                network: "tcp".into(),
                tls: is_tls,
                sni: query.get("sni").cloned().unwrap_or_default(),
                skip_cert_verify: skip_cert,
                reality_public_key: String::new(),
                reality_short_id: String::new(),
                ws_path: String::new(),
                alpn: Vec::new(),
                up_mbps: None,
                down_mbps: None,
                obfs: String::new(),
                obfs_password: String::new(),
                dialer_proxy: None,
                extra: json!({}),
            })
        }
        "wg" | "wireguard" => {
            let wg_port = url.port().unwrap_or(51820);
            let wg_name = url
                .fragment()
                .map(|f| url_decode(f))
                .unwrap_or_else(|| format!("WireGuard-{server}"));
            let mut extra = serde_json::Map::new();
            let priv_key = url_decode(url.username());
            if !priv_key.is_empty() {
                extra.insert("private_key".into(), Value::String(priv_key));
            }
            if let Some(pk) = query
                .get("publickey")
                .or_else(|| query.get("public_key"))
                .or_else(|| query.get("pk"))
            {
                extra.insert("peer_public_key".into(), Value::String(pk.clone()));
            }
            if let Some(psk) = query.get("presharedkey").or_else(|| query.get("psk")) {
                extra.insert("preshared_key".into(), Value::String(psk.clone()));
            }
            if let Some(addr) = query.get("address").or_else(|| query.get("ip")) {
                for part in addr.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if part.contains(':') {
                        extra.insert("ipv6".into(), Value::String(part.to_string()));
                    } else {
                        extra.insert("ip".into(), Value::String(part.to_string()));
                    }
                }
            }
            if let Some(mtu) = query.get("mtu").and_then(|m| m.parse::<u64>().ok()) {
                extra.insert("mtu".into(), json!(mtu));
            }
            Some(ProxyNode {
                name: sanitize_node_name(&wg_name),
                protocol: "wireguard".into(),
                server,
                port: wg_port,
                uuid: String::new(),
                username: String::new(),
                password: String::new(),
                method: String::new(),
                flow: String::new(),
                network: "udp".into(),
                tls: false,
                sni: String::new(),
                skip_cert_verify: false,
                reality_public_key: String::new(),
                reality_short_id: String::new(),
                ws_path: String::new(),
                alpn: Vec::new(),
                up_mbps: None,
                down_mbps: None,
                obfs: String::new(),
                obfs_password: String::new(),
                dialer_proxy: None,
                extra: Value::Object(extra),
            })
        }
        _ => None,
    }
}

fn parse_wireguard_conf(raw: &str) -> Option<ProxyNode> {
    let mut section = "";
    let mut private_key = String::new();
    let mut peer_public_key = String::new();
    let mut preshared_key = String::new();
    let mut ip = String::new();
    let mut ipv6 = String::new();
    let mut mtu: Option<u64> = None;
    let mut endpoint = String::new();

    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("[Interface]") {
            section = "interface";
            continue;
        }
        if trimmed.eq_ignore_ascii_case("[Peer]") {
            section = "peer";
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match (section, key.as_str()) {
            ("interface", "privatekey") => private_key = val.to_string(),
            ("interface", "address") => {
                for addr in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if addr.contains(':') {
                        if ipv6.is_empty() {
                            ipv6 = addr.to_string();
                        }
                    } else if ip.is_empty() {
                        ip = addr.to_string();
                    }
                }
            }
            ("interface", "mtu") => mtu = val.parse::<u64>().ok(),
            ("peer", "publickey") => peer_public_key = val.to_string(),
            ("peer", "presharedkey") => preshared_key = val.to_string(),
            ("peer", "endpoint") => endpoint = val.to_string(),
            _ => {}
        }
    }

    if private_key.is_empty() || peer_public_key.is_empty() || endpoint.is_empty() {
        return None;
    }

    let (server, port) = if let Some(rest) = endpoint.strip_prefix('[') {
        let (h, p) = rest.split_once("]:")?;
        (h.to_string(), p.parse::<u16>().ok()?)
    } else {
        let (h, p) = endpoint.rsplit_once(':')?;
        (h.to_string(), p.parse::<u16>().ok()?)
    };

    let mut extra = serde_json::Map::new();
    extra.insert("private_key".into(), Value::String(private_key));
    extra.insert("peer_public_key".into(), Value::String(peer_public_key));
    if !preshared_key.is_empty() {
        extra.insert("preshared_key".into(), Value::String(preshared_key));
    }
    if !ip.is_empty() {
        extra.insert("ip".into(), Value::String(ip));
    }
    if !ipv6.is_empty() {
        extra.insert("ipv6".into(), Value::String(ipv6));
    }
    if let Some(m) = mtu {
        extra.insert("mtu".into(), json!(m));
    }

    Some(ProxyNode {
        name: sanitize_node_name(&format!("WireGuard-{server}")),
        protocol: "wireguard".into(),
        server,
        port,
        uuid: String::new(),
        username: String::new(),
        password: String::new(),
        method: String::new(),
        flow: String::new(),
        network: "udp".into(),
        tls: false,
        sni: String::new(),
        skip_cert_verify: false,
        reality_public_key: String::new(),
        reality_short_id: String::new(),
        ws_path: String::new(),
        alpn: Vec::new(),
        up_mbps: None,
        down_mbps: None,
        obfs: String::new(),
        obfs_password: String::new(),
        dialer_proxy: None,
        extra: Value::Object(extra),
    })
}

fn url_decode(s: &str) -> String {
    url::form_urlencoded::parse(s.as_bytes())
        .map(|(k, v)| if v.is_empty() { k.into_owned() } else { format!("{k}={v}") })
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_and_hy2_and_sanitizes_name() {
        let nodes = parse_external_content(
            "vless://11111111-1111-1111-1111-111111111111@hk.example.com:443?security=reality&sni=www.apple.com&pbk=PUBKEY&sid=abcd&flow=xtls-rprx-vision#HK-01\n\
             hy2://pass123@jp.example.com:8443?sni=jp.example.com&insecure=1#JP-HY2",
        );
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].protocol, "vless");
        assert_eq!(nodes[0].reality_public_key, "PUBKEY");
        assert_eq!(nodes[1].protocol, "hysteria2");
        assert_eq!(nodes[1].password, "pass123");
    }

    #[test]
    fn parses_http_https_socks5_and_wireguard_sources() {
        let nodes = parse_external_content(
            "https://ur_user:ur_pass@proxy.ur.network:443?sni=proxy.ur.network#UR-HTTPS\n\
             http://u1:p1@1.2.3.4:8080#HTTP-Node\n\
             socks5://s_user:s_pass@socks.ur.network:1080#UR-SOCKS5",
        );
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].protocol, "https");
        assert_eq!(nodes[0].username, "ur_user");
        assert_eq!(nodes[0].password, "ur_pass");
        assert_eq!(nodes[0].port, 443);
        assert!(nodes[0].tls);
        assert_eq!(nodes[0].sni, "proxy.ur.network");
        assert_eq!(nodes[1].protocol, "http");
        assert_eq!(nodes[1].port, 8080);
        assert!(!nodes[1].tls);
        assert_eq!(nodes[2].protocol, "socks5");
        assert_eq!(nodes[2].username, "s_user");
        assert_eq!(nodes[2].password, "s_pass");
        assert_eq!(nodes[2].port, 1080);

        let wg_conf = "\
[Interface]
PrivateKey = PRIVKEY123=
Address = 10.0.0.2/32, fd00::2/128
MTU = 1280

[Peer]
PublicKey = PUBKEY456=
PresharedKey = PSK789=
Endpoint = wg.ur.network:51820
AllowedIPs = 0.0.0.0/0, ::/0
";
        let wg_nodes = parse_external_content(wg_conf);
        assert_eq!(wg_nodes.len(), 1);
        assert_eq!(wg_nodes[0].protocol, "wireguard");
        assert_eq!(wg_nodes[0].server, "wg.ur.network");
        assert_eq!(wg_nodes[0].port, 51820);
        assert_eq!(wg_nodes[0].extra["private_key"], "PRIVKEY123=");
        assert_eq!(wg_nodes[0].extra["peer_public_key"], "PUBKEY456=");
        assert_eq!(wg_nodes[0].extra["ip"], "10.0.0.2/32");
        assert_eq!(wg_nodes[0].extra["ipv6"], "fd00::2/128");
        assert_eq!(wg_nodes[0].extra["mtu"], 1280);
    }
}
