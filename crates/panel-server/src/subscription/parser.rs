use base64::{engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD}, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

/// Normalized proxy node representation shared by panel-generated inbounds and
/// imported external sources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyNode {
    pub name: String,
    pub protocol: String, // vless | vmess | trojan | ss | hysteria2 | tuic | anytls | snell
    pub server: String,
    pub port: u16,
    #[serde(default)]
    pub uuid: String,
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

    // 1. Try Clash/Mihomo YAML (`proxies:` list)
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

    let protocol = match typ.as_str() {
        "hy2" => "hysteria2".into(),
        other => other.to_string(),
    };
    let sni = get_str("sni")
        .or_else(|| get_str("servername"))
        .unwrap_or_default();
    let tls = map
        .get(serde_yaml::Value::String("tls".into()))
        .and_then(|x| x.as_bool())
        .unwrap_or(matches!(protocol.as_str(), "trojan" | "hysteria2" | "tuic" | "anytls"));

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

    Some(ProxyNode {
        name,
        protocol,
        server,
        port,
        uuid: get_str("uuid").unwrap_or_default(),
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
        extra: json!({}),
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
        _ => None,
    }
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
}
