use hmac::{Hmac, Mac};
use rand::RngCore;
use sha1::Sha1;
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha1 = Hmac<Sha1>;

const B32_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32_encode(data: &[u8]) -> String {
    let mut out = String::new();
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for &b in data {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32_ALPHABET[((buf >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32_ALPHABET[((buf << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for ch in s.trim().trim_end_matches('=').bytes() {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a',
            b'2'..=b'7' => ch - b'2' + 26,
            b' ' | b'-' => continue,
            _ => return None,
        };
        buf = (buf << 5) | val as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

pub fn generate_totp_secret() -> String {
    let mut bytes = [0u8; 20];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

pub fn build_otpauth_uri(issuer: &str, account: &str, secret: &str) -> String {
    let iss = url::form_urlencoded::byte_serialize(issuer.as_bytes()).collect::<String>();
    let acc = url::form_urlencoded::byte_serialize(account.as_bytes()).collect::<String>();
    format!("otpauth://totp/{iss}:{acc}?secret={secret}&issuer={iss}&digits=6&period=30")
}

pub fn compute_hotp(secret_bytes: &[u8], counter: u64) -> String {
    let mut mac = HmacSha1::new_from_slice(secret_bytes).expect("HMAC key");
    mac.update(&counter.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 0x0f) as usize;
    let bin = ((hash[offset] as u32 & 0x7f) << 24)
        | ((hash[offset + 1] as u32) << 16)
        | ((hash[offset + 2] as u32) << 8)
        | (hash[offset + 3] as u32);
    format!("{:06}", bin % 1_000_000)
}

/// Verifies a 6-digit TOTP code against Base32 secret with ±1 step (30s) drift tolerance.
pub fn verify_totp_code(secret_b32: &str, code: &str, unix_ts: Option<i64>) -> bool {
    let trimmed = code.trim();
    if trimmed.len() != 6 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Some(secret_bytes) = base32_decode(secret_b32) else {
        return false;
    };
    let now = unix_ts.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64
    });
    let step = now.div_euclid(30);
    for delta in -1..=1 {
        let ctr = (step + delta).max(0) as u64;
        if compute_hotp(&secret_bytes, ctr) == trimmed {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_base32_and_verify_work() {
        let secret = "JBSWY3DPEHPK3PXP";
        let raw = base32_decode(secret).unwrap();
        assert_eq!(base32_encode(&raw), secret);
        let code = compute_hotp(&raw, 100);
        assert!(verify_totp_code(secret, &code, Some(3000)));
        assert!(verify_totp_code(secret, &code, Some(3029)));
        assert!(!verify_totp_code(secret, "000000", Some(99999999)));
    }
}
