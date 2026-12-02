use std::collections::HashMap;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use shared_proto::SniMuxRuleSpec;

/// Manages native TCP SNI port multiplexing listeners (e.g. sharing 443 across proxy protocols & panel HTTPS).
pub struct SniMuxManager {
    /// Active listeners keyed by listen_port
    listeners: HashMap<u16, (Vec<SniMuxRuleSpec>, JoinHandle<()>)>,
}

impl SniMuxManager {
    pub fn new() -> Self {
        Self {
            listeners: HashMap::new(),
        }
    }

    pub async fn reconcile(&mut self, rules: &[SniMuxRuleSpec]) {
        let mut by_port: HashMap<u16, Vec<SniMuxRuleSpec>> = HashMap::new();
        for r in rules.iter().filter(|r| r.enabled) {
            by_port.entry(r.listen_port).or_default().push(r.clone());
        }

        // Abort listeners no longer present or whose rules changed
        let existing_ports: Vec<u16> = self.listeners.keys().copied().collect();
        for port in existing_ports {
            let changed = match by_port.get(&port) {
                None => true,
                Some(new_rules) => {
                    let old_json = serde_json::to_string(&self.listeners[&port].0).unwrap_or_default();
                    let new_json = serde_json::to_string(new_rules).unwrap_or_default();
                    old_json != new_json
                }
            };
            if changed {
                if let Some((_, handle)) = self.listeners.remove(&port) {
                    handle.abort();
                }
            }
        }

        // Spawn newly configured port muxers
        for (port, port_rules) in by_port {
            if self.listeners.contains_key(&port) {
                continue;
            }
            let rules_clone = port_rules.clone();
            let handle = tokio::spawn(run_sni_mux_listener(port, rules_clone));
            self.listeners.insert(port, (port_rules, handle));
        }
    }
}

async fn run_sni_mux_listener(port: u16, rules: Vec<SniMuxRuleSpec>) {
    let bind_addr = format!("0.0.0.0:{port}");
    let Ok(listener) = TcpListener::bind(&bind_addr).await else {
        tracing::error!("SNI mux failed to bind on {bind_addr}");
        return;
    };
    tracing::info!("SNI mux listening on {bind_addr} with {} rules", rules.len());

    loop {
        let Ok((mut inbound, _peer)) = listener.accept().await else {
            continue;
        };
        let rules_ref = rules.clone();
        tokio::spawn(async move {
            let mut peek_buf = vec![0u8; 4096];
            // Wait briefly for initial ClientHello bytes without consuming them
            let sni = match tokio::time::timeout(
                std::time::Duration::from_millis(800),
                inbound.peek(&mut peek_buf),
            )
            .await
            {
                Ok(Ok(n)) if n > 5 => parse_tls_client_hello_sni(&peek_buf[..n]),
                _ => None,
            };

            let matched = select_rule(&rules_ref, sni.as_deref());
            let Some(rule) = matched else {
                return;
            };
            let target = format!("{}:{}", rule.target_host, rule.target_port);
            let Ok(mut outbound) = TcpStream::connect(&target).await else {
                return;
            };
            let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
        });
    }
}

pub fn select_rule<'a>(rules: &'a [SniMuxRuleSpec], sni: Option<&str>) -> Option<&'a SniMuxRuleSpec> {
    if let Some(host) = sni.map(|s| s.to_ascii_lowercase()) {
        // 1. Exact SNI match
        if let Some(r) = rules
            .iter()
            .find(|r| !r.is_default && r.sni_pattern.eq_ignore_ascii_case(&host))
        {
            return Some(r);
        }
        // 2. Wildcard suffix match e.g. *.example.com
        for r in rules.iter().filter(|r| !r.is_default) {
            let pat = r.sni_pattern.to_ascii_lowercase();
            if let Some(suffix) = pat.strip_prefix("*.") {
                if host == suffix || host.ends_with(&format!(".{suffix}")) {
                    return Some(r);
                }
            }
        }
    }
    // 3. Explicit default fallback rule or "*" pattern
    rules
        .iter()
        .find(|r| r.is_default || r.sni_pattern == "*")
        .or_else(|| rules.first())
}

/// Zero-allocation parser extracting SNI hostname from a TLS ClientHello record.
pub fn parse_tls_client_hello_sni(buf: &[u8]) -> Option<String> {
    // TLS record: type=0x16 (Handshake), version(2), length(2)
    if buf.len() < 9 || buf[0] != 0x16 {
        return None;
    }
    let rec_len = u16::from_be_bytes([buf[3], buf[4]]) as usize;
    let payload = buf.get(5..5 + rec_len.min(buf.len() - 5))?;

    // Handshake: msg_type=0x01 (ClientHello), len(3)
    if payload.len() < 4 || payload[0] != 0x01 {
        return None;
    }
    let mut pos = 4;
    // ClientHello: legacy_version(2) + random(32) = 34 bytes
    pos += 34;
    if pos >= payload.len() {
        return None;
    }
    // session_id
    let sid_len = payload[pos] as usize;
    pos += 1 + sid_len;
    if pos + 2 > payload.len() {
        return None;
    }
    // cipher_suites
    let cs_len = u16::from_be_bytes([payload[pos], payload[pos + 1]]) as usize;
    pos += 2 + cs_len;
    if pos + 1 > payload.len() {
        return None;
    }
    // compression_methods
    let cm_len = payload[pos] as usize;
    pos += 1 + cm_len;
    if pos + 2 > payload.len() {
        return None;
    }
    // extensions total length
    let ext_total = u16::from_be_bytes([payload[pos], payload[pos + 1]]) as usize;
    pos += 2;
    let ext_end = (pos + ext_total).min(payload.len());

    while pos + 4 <= ext_end {
        let ext_type = u16::from_be_bytes([payload[pos], payload[pos + 1]]);
        let ext_len = u16::from_be_bytes([payload[pos + 2], payload[pos + 3]]) as usize;
        pos += 4;
        if pos + ext_len > ext_end {
            break;
        }
        if ext_type == 0x0000 {
            // server_name extension: list_len(2), name_type(1), name_len(2), name
            let ext_data = &payload[pos..pos + ext_len];
            if ext_data.len() >= 5 {
                let mut epos = 2;
                while epos + 3 <= ext_data.len() {
                    let name_type = ext_data[epos];
                    let name_len = u16::from_be_bytes([ext_data[epos + 1], ext_data[epos + 2]]) as usize;
                    epos += 3;
                    if epos + name_len > ext_data.len() {
                        break;
                    }
                    if name_type == 0x00 {
                        return std::str::from_utf8(&ext_data[epos..epos + name_len])
                            .ok()
                            .map(|s| s.to_string());
                    }
                    epos += name_len;
                }
            }
        }
        pos += ext_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_client_hello(sni: &str) -> Vec<u8> {
        let name = sni.as_bytes();
        let sni_list_len = (1 + 2 + name.len()) as u16;
        let sni_ext_len = 2 + sni_list_len;
        let mut ext = Vec::new();
        // extension type: server_name (0x0000)
        ext.extend_from_slice(&0x0000u16.to_be_bytes());
        ext.extend_from_slice(&sni_ext_len.to_be_bytes());
        ext.extend_from_slice(&sni_list_len.to_be_bytes());
        ext.push(0x00); // host_name
        ext.extend_from_slice(&(name.len() as u16).to_be_bytes());
        ext.extend_from_slice(name);

        let mut body = Vec::new();
        body.extend_from_slice(&[0x03, 0x03]); // TLS 1.2 legacy version
        body.extend_from_slice(&[0xaa; 32]); // random
        body.push(0x00); // session_id len
        body.extend_from_slice(&2u16.to_be_bytes()); // cipher_suites len
        body.extend_from_slice(&[0x13, 0x01]);
        body.push(0x01); // compression_methods len
        body.push(0x00); // null compression
        body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        body.extend_from_slice(&ext);

        let hs_len = body.len() as u32;
        let mut hs = Vec::new();
        hs.push(0x01); // ClientHello
        hs.extend_from_slice(&hs_len.to_be_bytes()[1..4]);
        hs.extend_from_slice(&body);

        let mut rec = Vec::new();
        rec.push(0x16); // Handshake
        rec.extend_from_slice(&[0x03, 0x01]); // TLS 1.0 record layer
        rec.extend_from_slice(&(hs.len() as u16).to_be_bytes());
        rec.extend_from_slice(&hs);
        rec
    }

    #[test]
    fn parses_sni_and_selects_exact_wildcard_and_default_rules() {
        let pkt = build_client_hello("edge.corp.example.com");
        assert_eq!(
            parse_tls_client_hello_sni(&pkt).as_deref(),
            Some("edge.corp.example.com")
        );
        assert_eq!(parse_tls_client_hello_sni(b"GET / HTTP/1.1\r\n"), None);

        let rules = vec![
            SniMuxRuleSpec {
                id: "r-def".into(),
                listen_port: 443,
                sni_pattern: "*".into(),
                target_host: "127.0.0.1".into(),
                target_port: 8443,
                is_default: true,
                enabled: true,
            },
            SniMuxRuleSpec {
                id: "r-wild".into(),
                listen_port: 443,
                sni_pattern: "*.example.com".into(),
                target_host: "127.0.0.1".into(),
                target_port: 9443,
                is_default: false,
                enabled: true,
            },
            SniMuxRuleSpec {
                id: "r-exact".into(),
                listen_port: 443,
                sni_pattern: "api.example.com".into(),
                target_host: "127.0.0.1".into(),
                target_port: 7443,
                is_default: false,
                enabled: true,
            },
        ];

        assert_eq!(
            select_rule(&rules, Some("api.example.com")).map(|r| r.id.as_str()),
            Some("r-exact")
        );
        assert_eq!(
            select_rule(&rules, Some("sub.example.com")).map(|r| r.id.as_str()),
            Some("r-wild")
        );
        assert_eq!(
            select_rule(&rules, Some("other.org")).map(|r| r.id.as_str()),
            Some("r-def")
        );
        assert_eq!(select_rule(&rules, None).map(|r| r.id.as_str()), Some("r-def"));
    }
}
