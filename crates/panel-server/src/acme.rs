use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD}, Engine as _};
use chrono::Utc;
use hmac::{Hmac, Mac};
use instant_acme::{
    Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt,
    NewAccount, NewOrder, OrderStatus,
};
use rcgen::{CertificateParams, DistinguishedName, KeyPair};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Sha1;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

use crate::crypto::MasterCipher;
use crate::db::models::CertificateSecret;
use crate::db::Db;

type HmacSha1 = Hmac<Sha1>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealityKeypair {
    pub private_key: String,
    pub public_key: String,
    pub short_id: String,
}

/// Generates a real Curve25519 keypair compatible with Xray / sing-box REALITY.
pub fn generate_reality_keypair() -> RealityKeypair {
    let mut secret_bytes = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut secret_bytes);
    let secret = x25519_dalek::StaticSecret::from(secret_bytes);
    let public = x25519_dalek::PublicKey::from(&secret);
    let mut sid_bytes = [0u8; 8];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut sid_bytes);
    RealityKeypair {
        private_key: URL_SAFE_NO_PAD.encode(secret.to_bytes()),
        public_key: URL_SAFE_NO_PAD.encode(public.as_bytes()),
        short_id: hex::encode(sid_bytes),
    }
}

/// Generates a quick self-signed certificate (valid 365 days) for testing or Hysteria2/AnyTLS.
pub fn generate_self_signed(domain: &str) -> Result<(String, String, i64)> {
    let mut params = CertificateParams::new(vec![domain.to_string()])?;
    let mut dn = DistinguishedName::new();
    dn.push(rcgen::DnType::CommonName, domain);
    params.distinguished_name = dn;
    let key_pair = KeyPair::generate()?;
    let cert = params.self_signed(&key_pair)?;
    let expires_at = Utc::now().timestamp() + 365 * 86400;
    Ok((cert.pem(), key_pair.serialize_pem(), expires_at))
}

#[derive(Debug, Deserialize)]
struct DnsCreds {
    // Cloudflare
    #[serde(default)]
    api_token: String,
    #[serde(default)]
    zone_id: String,
    // AliDNS
    #[serde(default)]
    access_key_id: String,
    #[serde(default)]
    access_key_secret: String,
}

pub async fn issue_acme_dns01(
    db: &Db,
    cipher: &MasterCipher,
    cert: &CertificateSecret,
) -> Result<(String, String, i64)> {
    let creds_enc = cert
        .credentials_enc
        .as_ref()
        .ok_or_else(|| anyhow!("missing DNS API credentials for ACME"))?;
    let creds_json = cipher.decrypt_str(creds_enc)?;
    let creds: DnsCreds = serde_json::from_str(&creds_json).context("invalid DNS credentials JSON")?;

    let acct = load_or_create_acme_account(db, cipher).await?;
    let domain = cert.domain.trim().to_string();
    let identifiers = if domain.starts_with("*.") {
        let apex = domain.trim_start_matches("*.");
        vec![Identifier::Dns(domain.clone()), Identifier::Dns(apex.to_string())]
    } else {
        vec![Identifier::Dns(domain.clone())]
    };

    let mut order = acct.new_order(&NewOrder { identifiers: &identifiers }).await?;
    let authorizations = order.authorizations().await?;

    let mut cleanup_records: Vec<(String, String, String)> = Vec::new();
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;

    for authz in &authorizations {
        if matches!(authz.status, AuthorizationStatus::Valid) {
            continue;
        }
        let chall = authz
            .challenges
            .iter()
            .find(|c| c.r#type == ChallengeType::Dns01)
            .ok_or_else(|| anyhow!("ACME server offered no dns-01 challenge"))?;
        let key_auth = order.key_authorization(chall);
        let txt_val = key_auth.dns_value();
        let Identifier::Dns(ref auth_domain) = authz.identifier;
        let record_name = format!("_acme-challenge.{}", auth_domain.trim_start_matches("*."));

        let (zone_id, rec_id) = match cert.provider.as_str() {
            "cloudflare" => cf_create_txt(&http, &creds, &record_name, &txt_val).await?,
            "alidns" => (
                String::new(),
                alidns_create_txt(&http, &creds, &record_name, &txt_val).await?,
            ),
            other => bail!("unsupported ACME provider: {other}"),
        };
        cleanup_records.push((zone_id, record_name, rec_id));
        order.set_challenge_ready(&chall.url).await?;
    }

    // Wait for DNS propagation + validation
    tokio::time::sleep(Duration::from_secs(6)).await;
    let mut attempts = 0;
    let final_res = loop {
        attempts += 1;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let state = order.state();
        match state.status {
            OrderStatus::Ready => break Ok(()),
            OrderStatus::Invalid => break Err(anyhow!("ACME order became invalid")),
            OrderStatus::Pending if attempts < 20 => {
                order.refresh().await?;
            }
            _ => break Err(anyhow!("ACME order timed out")),
        }
    };

    // Always clean up TXT records
    for (zid, rname, rid) in cleanup_records {
        match cert.provider.as_str() {
            "cloudflare" => {
                let _ = cf_delete_txt(&http, &creds, &zid, &rid).await;
            }
            "alidns" => {
                let _ = alidns_delete_txt(&http, &creds, &rid, &rname).await;
            }
            _ => {}
        }
    }
    final_res?;

    let mut params = CertificateParams::new(vec![domain.clone()])?;
    params.distinguished_name = DistinguishedName::new();
    let kp = KeyPair::generate()?;
    let csr = params.serialize_request(&kp)?;
    order.finalize(csr.der()).await?;

    let cert_chain_pem = loop {
        match order.certificate().await? {
            Some(pem) => break pem,
            None => tokio::time::sleep(Duration::from_secs(2)).await,
        }
    };

    let expires_at = Utc::now().timestamp() + 89 * 86400;
    let key_pem = kp.serialize_pem();
    let key_enc = cipher.encrypt_str(&key_pem)?;
    db.update_certificate_material(&cert.id, &cert_chain_pem, key_enc, expires_at)
        .await?;
    Ok((cert_chain_pem, key_pem, expires_at))
}

/// Issues or renews a certificate using Let's Encrypt HTTP-01 challenge (`/.well-known/acme-challenge/{token}`).
pub async fn issue_acme_http01(
    db: &Db,
    cipher: &MasterCipher,
    cert: &CertificateSecret,
    challenges: &Arc<RwLock<HashMap<String, String>>>,
) -> Result<(String, String, i64)> {
    let domain = cert.domain.trim().to_string();
    if domain.starts_with("*.") {
        bail!("wildcard certificates require DNS-01; HTTP-01 only supports exact domains");
    }

    let acct = load_or_create_acme_account(db, cipher).await?;
    let identifiers = vec![Identifier::Dns(domain.clone())];
    let mut order = acct.new_order(&NewOrder { identifiers: &identifiers }).await?;
    let authorizations = order.authorizations().await?;

    let mut inserted_tokens = Vec::new();
    for authz in &authorizations {
        if matches!(authz.status, AuthorizationStatus::Valid) {
            continue;
        }
        let chall = authz
            .challenges
            .iter()
            .find(|c| c.r#type == ChallengeType::Http01)
            .ok_or_else(|| anyhow!("ACME server offered no http-01 challenge"))?;
        let key_auth = order.key_authorization(chall);
        {
            let mut guard = challenges.write().await;
            guard.insert(chall.token.clone(), key_auth.as_str().to_string());
        }
        inserted_tokens.push(chall.token.clone());
        order.set_challenge_ready(&chall.url).await?;
    }

    let mut attempts = 0;
    let final_res = loop {
        attempts += 1;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let state = order.state();
        match state.status {
            OrderStatus::Ready => break Ok(()),
            OrderStatus::Invalid => break Err(anyhow!("ACME HTTP-01 order became invalid")),
            OrderStatus::Pending if attempts < 20 => {
                order.refresh().await?;
            }
            _ => break Err(anyhow!("ACME HTTP-01 order timed out")),
        }
    };

    {
        let mut guard = challenges.write().await;
        for tok in inserted_tokens {
            guard.remove(&tok);
        }
    }
    final_res?;

    let mut params = CertificateParams::new(vec![domain.clone()])?;
    params.distinguished_name = DistinguishedName::new();
    let kp = KeyPair::generate()?;
    let csr = params.serialize_request(&kp)?;
    order.finalize(csr.der()).await?;

    let cert_chain_pem = loop {
        match order.certificate().await? {
            Some(pem) => break pem,
            None => tokio::time::sleep(Duration::from_secs(2)).await,
        }
    };

    let expires_at = Utc::now().timestamp() + 89 * 86400;
    let key_pem = kp.serialize_pem();
    let key_enc = cipher.encrypt_str(&key_pem)?;
    db.update_certificate_material(&cert.id, &cert_chain_pem, key_enc, expires_at)
        .await?;
    Ok((cert_chain_pem, key_pem, expires_at))
}

async fn load_or_create_acme_account(
    db: &Db,
    cipher: &MasterCipher,
) -> Result<Account> {
    if let Some(val) = db.get_setting("acme_account_enc").await? {
        if let Some(b64) = val.as_str() {
            if let Ok(raw) = B64.decode(b64) {
                if let Ok(json_str) = cipher.decrypt_str(&raw) {
                    if let Ok(creds) = serde_json::from_str::<AccountCredentials>(&json_str) {
                        let acct = Account::from_credentials(creds).await?;
                        return Ok(acct);
                    }
                }
            }
        }
    }
    let (acct, creds) = Account::create(
        &NewAccount {
            contact: &[],
            terms_of_service_agreed: true,
            only_return_existing: false,
        },
        LetsEncrypt::Production.url(),
        None,
    )
    .await?;
    let enc = cipher.encrypt_str(&serde_json::to_string(&creds)?)?;
    db.set_setting("acme_account_enc", Value::String(B64.encode(enc)))
        .await?;
    Ok(acct)
}

async fn cf_resolve_zone_id(http: &reqwest::Client, creds: &DnsCreds, record_name: &str) -> Result<String> {
    if !creds.zone_id.trim().is_empty() {
        return Ok(creds.zone_id.trim().to_string());
    }
    let clean = record_name.trim_start_matches("_acme-challenge.");
    let parts: Vec<&str> = clean.split('.').collect();
    if parts.len() >= 2 {
        let zone_name = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        let resp: Value = http
            .get("https://api.cloudflare.com/client/v4/zones")
            .bearer_auth(&creds.api_token)
            .query(&[("name", zone_name.as_str())])
            .send()
            .await?
            .json()
            .await?;
        if let Some(id) = resp["result"][0]["id"].as_str() {
            return Ok(id.to_string());
        }
    }
    bail!("unable to resolve Cloudflare Zone ID for {record_name}")
}

async fn cf_create_txt(
    http: &reqwest::Client,
    creds: &DnsCreds,
    name: &str,
    value: &str,
) -> Result<(String, String)> {
    let zone_id = cf_resolve_zone_id(http, creds, name).await?;
    let resp: Value = http
        .post(format!(
            "https://api.cloudflare.com/client/v4/zones/{zone_id}/dns_records"
        ))
        .bearer_auth(&creds.api_token)
        .json(&json!({
            "type": "TXT",
            "name": name,
            "content": value,
            "ttl": 60
        }))
        .send()
        .await?
        .json()
        .await?;
    if !resp["success"].as_bool().unwrap_or(false) {
        bail!("Cloudflare DNS record creation failed: {resp}");
    }
    let rec_id = resp["result"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    Ok((zone_id, rec_id))
}

async fn cf_delete_txt(
    http: &reqwest::Client,
    creds: &DnsCreds,
    zone_id: &str,
    record_id: &str,
) -> Result<()> {
    if zone_id.is_empty() || record_id.is_empty() {
        return Ok(());
    }
    let _ = http
        .delete(format!(
            "https://api.cloudflare.com/client/v4/zones/{zone_id}/dns_records/{record_id}"
        ))
        .bearer_auth(&creds.api_token)
        .send()
        .await?;
    Ok(())
}

fn alidns_sign(params: &BTreeMap<String, String>, secret: &str) -> String {
    let pct = |s: &str| {
        url::form_urlencoded::byte_serialize(s.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
            .replace('*', "%2A")
            .replace("%7E", "~")
    };
    let canonical: String = params
        .iter()
        .map(|(k, v)| format!("{}={}", pct(k), pct(v)))
        .collect::<Vec<_>>()
        .join("&");
    let string_to_sign = format!("GET&%2F&{}", pct(&canonical));
    let mut mac = HmacSha1::new_from_slice(format!("{secret}&").as_bytes()).expect("hmac");
    mac.update(string_to_sign.as_bytes());
    B64.encode(mac.finalize().into_bytes())
}

async fn alidns_create_txt(
    http: &reqwest::Client,
    creds: &DnsCreds,
    full_name: &str,
    value: &str,
) -> Result<String> {
    let clean = full_name.trim_end_matches('.');
    let parts: Vec<&str> = clean.split('.').collect();
    if parts.len() < 3 {
        bail!("cannot split AliDNS domain for {full_name}");
    }
    let domain_name = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
    let rr = parts[..parts.len() - 2].join(".");

    let mut params = BTreeMap::new();
    params.insert("Action".into(), "AddDomainRecord".into());
    params.insert("DomainName".into(), domain_name);
    params.insert("RR".into(), rr);
    params.insert("Type".into(), "TXT".into());
    params.insert("Value".into(), value.into());
    params.insert("Format".into(), "JSON".into());
    params.insert("Version".into(), "2015-01-09".into());
    params.insert("AccessKeyId".into(), creds.access_key_id.clone());
    params.insert("SignatureMethod".into(), "HMAC-SHA1".into());
    params.insert("Timestamp".into(), Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
    params.insert("SignatureVersion".into(), "1.0".into());
    params.insert("SignatureNonce".into(), uuid::Uuid::new_v4().to_string());

    let sig = alidns_sign(&params, &creds.access_key_secret);
    params.insert("Signature".into(), sig);

    let resp: Value = http
        .get("https://alidns.aliyuncs.com/")
        .query(&params)
        .send()
        .await?
        .json()
        .await?;
    resp["RecordId"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("AliDNS failed: {resp}"))
}

async fn alidns_delete_txt(
    http: &reqwest::Client,
    creds: &DnsCreds,
    record_id: &str,
    _name: &str,
) -> Result<()> {
    if record_id.is_empty() {
        return Ok(());
    }
    let mut params = BTreeMap::new();
    params.insert("Action".into(), "DeleteDomainRecord".into());
    params.insert("RecordId".into(), record_id.into());
    params.insert("Format".into(), "JSON".into());
    params.insert("Version".into(), "2015-01-09".into());
    params.insert("AccessKeyId".into(), creds.access_key_id.clone());
    params.insert("SignatureMethod".into(), "HMAC-SHA1".into());
    params.insert("Timestamp".into(), Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
    params.insert("SignatureVersion".into(), "1.0".into());
    params.insert("SignatureNonce".into(), uuid::Uuid::new_v4().to_string());
    let sig = alidns_sign(&params, &creds.access_key_secret);
    params.insert("Signature".into(), sig);
    let _ = http.get("https://alidns.aliyuncs.com/").query(&params).send().await;
    Ok(())
}
