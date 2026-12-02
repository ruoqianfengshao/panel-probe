use anyhow::{anyhow, bail, Result};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ciborium::value::Value as CborValue;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::{EncodedPoint, FieldBytes};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct PendingChallenge {
    pub user_id: Option<String>,
    pub rp_id: String,
    pub created_at: Instant,
}

pub struct WebAuthnState {
    challenges: Mutex<HashMap<String, PendingChallenge>>,
}

impl Default for WebAuthnState {
    fn default() -> Self {
        Self {
            challenges: Mutex::new(HashMap::new()),
        }
    }
}

impl WebAuthnState {
    pub fn issue_challenge(&self, user_id: Option<String>, rp_id: String) -> String {
        let mut raw = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
        let b64 = URL_SAFE_NO_PAD.encode(raw);
        let mut map = self.challenges.lock().expect("webauthn lock");
        let now = Instant::now();
        map.retain(|_, v| now.duration_since(v.created_at) < Duration::from_secs(300));
        map.insert(
            b64.clone(),
            PendingChallenge {
                user_id,
                rp_id,
                created_at: now,
            },
        );
        b64
    }

    pub fn take_challenge(&self, challenge_b64: &str) -> Option<PendingChallenge> {
        let mut map = self.challenges.lock().expect("webauthn lock");
        let item = map.remove(challenge_b64)?;
        if Instant::now().duration_since(item.created_at) > Duration::from_secs(300) {
            return None;
        }
        Some(item)
    }
}

pub fn decode_b64url(s: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(s)
        .or_else(|_| URL_SAFE.decode(s))
        .map_err(|e| anyhow!("invalid base64url: {e}"))
}

/// Parses WebAuthn attestationObject (CBOR) + authData and extracts (credential_id_b64url, x_b64, y_b64).
/// Supports ES256 (COSE alg -7, EC2 P-256 curve 1) used by all modern Passkeys (Apple/Android/1Password/Chrome).
pub fn parse_registration_attestation(
    attestation_obj_b64: &str,
    client_data_json_b64: &str,
    expected_challenge: &str,
) -> Result<(String, String, String)> {
    let cdj_bytes = decode_b64url(client_data_json_b64)?;
    let cdj: serde_json::Value = serde_json::from_slice(&cdj_bytes)?;
    if cdj["type"].as_str() != Some("webauthn.create") {
        bail!("unexpected clientDataJSON type");
    }
    if cdj["challenge"].as_str() != Some(expected_challenge) {
        bail!("webauthn challenge mismatch");
    }

    let att_bytes = decode_b64url(attestation_obj_b64)?;
    let att_cbor: CborValue = ciborium::from_reader(&att_bytes[..])?;
    let CborValue::Map(entries) = att_cbor else {
        bail!("attestationObject must be CBOR map");
    };
    let mut auth_data_bytes: Option<Vec<u8>> = None;
    for (k, v) in entries {
        if let (CborValue::Text(key), CborValue::Bytes(bytes)) = (k, v) {
            if key == "authData" {
                auth_data_bytes = Some(bytes);
                break;
            }
        }
    }
    let auth_data = auth_data_bytes.ok_or_else(|| anyhow!("missing authData in attestationObject"))?;
    // authData layout: rpIdHash(32) | flags(1) | signCount(4) | attestedCredentialData(...)
    if auth_data.len() < 55 {
        bail!("authData too short");
    }
    let flags = auth_data[32];
    if (flags & 0x40) == 0 {
        bail!("AT flag not set in authData");
    }
    // Skip rpIdHash(32) + flags(1) + signCount(4) + aaguid(16) = 53 bytes
    let cred_len = u16::from_be_bytes([auth_data[53], auth_data[54]]) as usize;
    let cred_start = 55;
    let cred_end = cred_start + cred_len;
    if auth_data.len() <= cred_end {
        bail!("missing credential public key bytes");
    }
    let cred_id_b64 = URL_SAFE_NO_PAD.encode(&auth_data[cred_start..cred_end]);
    let cose_cbor: CborValue = ciborium::from_reader(&auth_data[cred_end..])?;
    let CborValue::Map(cose_map) = cose_cbor else {
        bail!("COSE public key must be CBOR map");
    };

    let mut x_bytes: Option<Vec<u8>> = None;
    let mut y_bytes: Option<Vec<u8>> = None;
    let mut alg: Option<i128> = None;

    for (k, v) in cose_map {
        if let CborValue::Integer(int_key) = k {
            let kn: i128 = int_key.into();
            match (kn, v) {
                (3, CborValue::Integer(a)) => alg = Some(a.into()),
                (-2, CborValue::Bytes(b)) => x_bytes = Some(b),
                (-3, CborValue::Bytes(b)) => y_bytes = Some(b),
                _ => {}
            }
        }
    }

    if alg != Some(-7) {
        bail!("only ES256 (COSE alg -7) Passkeys are supported, got {:?}", alg);
    }
    let x = x_bytes.ok_or_else(|| anyhow!("missing EC2 x coordinate"))?;
    let y = y_bytes.ok_or_else(|| anyhow!("missing EC2 y coordinate"))?;
    if x.len() != 32 || y.len() != 32 {
        bail!("invalid P-256 coordinate length");
    }
    // Validate point fits curve
    let _ = verifying_key_from_xy(&x, &y)?;
    Ok((
        cred_id_b64,
        URL_SAFE_NO_PAD.encode(&x),
        URL_SAFE_NO_PAD.encode(&y),
    ))
}

fn verifying_key_from_xy(x: &[u8], y: &[u8]) -> Result<VerifyingKey> {
    let xb = FieldBytes::from_slice(x);
    let yb = FieldBytes::from_slice(y);
    let pt = EncodedPoint::from_affine_coordinates(xb, yb, false);
    VerifyingKey::from_encoded_point(&pt).map_err(|e| anyhow!("invalid P-256 key: {e}"))
}

/// Verifies WebAuthn assertion response and returns updated sign_count.
pub fn verify_login_assertion(
    x_b64: &str,
    y_b64: &str,
    prev_sign_count: i64,
    authenticator_data_b64: &str,
    client_data_json_b64: &str,
    signature_b64: &str,
    expected_challenge: &str,
) -> Result<i64> {
    let cdj_bytes = decode_b64url(client_data_json_b64)?;
    let cdj: serde_json::Value = serde_json::from_slice(&cdj_bytes)?;
    if cdj["type"].as_str() != Some("webauthn.get") {
        bail!("unexpected clientDataJSON type");
    }
    if cdj["challenge"].as_str() != Some(expected_challenge) {
        bail!("webauthn challenge mismatch");
    }

    let auth_data = decode_b64url(authenticator_data_b64)?;
    if auth_data.len() < 37 {
        bail!("authenticatorData too short");
    }
    let sign_count = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]) as i64;
    if prev_sign_count > 0 && sign_count > 0 && sign_count <= prev_sign_count {
        bail!("signCount regression detected");
    }

    let cdj_hash = Sha256::digest(&cdj_bytes);
    let mut signed_msg = Vec::with_capacity(auth_data.len() + 32);
    signed_msg.extend_from_slice(&auth_data);
    signed_msg.extend_from_slice(&cdj_hash);

    let x = decode_b64url(x_b64)?;
    let y = decode_b64url(y_b64)?;
    let vk = verifying_key_from_xy(&x, &y)?;
    let sig_bytes = decode_b64url(signature_b64)?;
    let sig = Signature::from_der(&sig_bytes).map_err(|e| anyhow!("invalid DER signature: {e}"))?;
    vk.verify(&signed_msg, &sig)
        .map_err(|e| anyhow!("passkey signature verification failed: {e}"))?;

    Ok(sign_count.max(prev_sign_count))
}
