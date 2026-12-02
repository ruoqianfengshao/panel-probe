use anyhow::{anyhow, bail, Result};
use reqwest::redirect::Policy;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use url::Url;

pub fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_disallowed_v4(mapped);
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_ula_v6(v6)
                || is_link_local_v6(v6)
        }
    }
}

fn is_disallowed_v4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    let is_cgnat = octets[0] == 100 && (64..=127).contains(&octets[1]);
    let is_benchmark = octets[0] == 198 && (octets[1] == 18 || octets[1] == 19);
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_unspecified()
        || v4.is_documentation()
        || octets[0] == 0
        || is_cgnat
        || is_benchmark
}

fn is_ula_v6(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xfe00) == 0xfc00
}

fn is_link_local_v6(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

pub async fn validate_external_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim()).map_err(|e| anyhow!("invalid URL: {e}"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => bail!("unsupported URL scheme: {other}"),
    }
    let host = url.host_str().ok_or_else(|| anyhow!("URL missing host"))?;
    if host.eq_ignore_ascii_case("localhost") {
        bail!("localhost is not allowed");
    }
    let port = url.port_or_known_default().unwrap_or(443);

    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_disallowed_ip(ip) {
            bail!("disallowed private/reserved IP address: {ip}");
        }
        return Ok(url);
    }

    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| anyhow!("DNS lookup failed for {host}: {e}"))?;
    let mut resolved_any = false;
    for addr in addrs {
        resolved_any = true;
        if is_disallowed_ip(addr.ip()) {
            bail!("URL host {host} resolved to disallowed IP {}", addr.ip());
        }
    }
    if !resolved_any {
        bail!("DNS lookup returned no addresses for {host}");
    }
    Ok(url)
}

/// Fetches a remote resource with SSRF validation across up to 3 redirects and strict size bounds.
pub async fn fetch_url_bounded(
    raw_url: &str,
    max_bytes: usize,
    timeout_secs: u64,
    user_agent: &str,
) -> Result<(Vec<u8>, Option<String>)> {
    fetch_url_bounded_opts(raw_url, max_bytes, timeout_secs, user_agent, false).await
}

pub async fn fetch_url_bounded_opts(
    raw_url: &str,
    max_bytes: usize,
    timeout_secs: u64,
    user_agent: &str,
    allow_local: bool,
) -> Result<(Vec<u8>, Option<String>)> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(user_agent)
        .build()?;

    let mut current = if allow_local {
        let u = Url::parse(raw_url.trim()).map_err(|e| anyhow!("invalid URL: {e}"))?;
        match u.scheme() {
            "http" | "https" => u,
            other => bail!("unsupported URL scheme: {other}"),
        }
    } else {
        validate_external_url(raw_url).await?
    };
    for _hop in 0..=3 {
        let mut resp = client.get(current.clone()).send().await?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow!("redirect without Location header"))?;
            let next = current.join(loc)?;
            current = if allow_local {
                next
            } else {
                validate_external_url(next.as_str()).await?
            };
            continue;
        }
        if !resp.status().is_success() {
            bail!("upstream returned HTTP {}", resp.status());
        }
        if let Some(len) = resp.content_length() {
            if len as usize > max_bytes {
                bail!("upstream content-length ({len}) exceeds limit ({max_bytes})");
            }
        }
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            if buf.len() + chunk.len() > max_bytes {
                bail!("upstream body exceeded max_bytes ({max_bytes})");
            }
            buf.extend_from_slice(&chunk);
        }
        return Ok((buf, etag));
    }
    bail!("too many redirects")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_and_metadata_ips() {
        assert!(is_disallowed_ip("127.0.0.1".parse().unwrap()));
        assert!(is_disallowed_ip("10.0.0.1".parse().unwrap()));
        assert!(is_disallowed_ip("192.168.1.1".parse().unwrap()));
        assert!(is_disallowed_ip("169.254.169.254".parse().unwrap()));
        assert!(is_disallowed_ip("100.64.0.1".parse().unwrap()));
        assert!(is_disallowed_ip("::1".parse().unwrap()));
        assert!(is_disallowed_ip("fc00::1".parse().unwrap()));
        assert!(!is_disallowed_ip("1.1.1.1".parse().unwrap()));
        assert!(!is_disallowed_ip("8.8.8.8".parse().unwrap()));
    }
}
