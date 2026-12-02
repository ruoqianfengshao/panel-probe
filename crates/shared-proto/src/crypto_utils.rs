use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// Deterministically derives a fixed-length Base64 PSK for Shadowsocks 2022
/// (`16` bytes for aes-128-gcm, `32` bytes for aes-256-gcm / chacha20)
/// from a user's master `proxy_password`.
pub fn derive_ss2022_user_key(master_password: &str, key_bytes: usize, salt: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(master_password.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(b"ss2022:");
    mac.update(salt.as_bytes());
    let digest = mac.finalize().into_bytes();
    let len = key_bytes.clamp(16, 32);
    B64.encode(&digest[..len])
}

/// Computes lowercase hex SHA-256 of arbitrary bytes.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Constant-time token/hash comparison.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Generates a deterministic short email/tag identifier used inside Xray/sing-box
/// configs so stats API reports map cleanly back to `user_id`.
pub fn kernel_user_tag(user_id: &str) -> String {
    format!("u_{}", user_id.replace('-', ""))
}

/// Encodes `(user_id, inbound_id)` into a stats identifier so node-agent preserves
/// per-inbound traffic attribution and `traffic_multiplier` billing.
pub fn inbound_user_tag(user_id: &str, inbound_id: &str) -> String {
    format!("{}@{}", kernel_user_tag(user_id), inbound_id)
}

/// Splits an encoded `inbound_user_tag` back into `(kernel_user_tag, Option<inbound_id>)`.
pub fn split_inbound_user_tag(tag: &str) -> (&str, Option<&str>) {
    match tag.split_once('@') {
        Some((u, inb)) if !inb.is_empty() => (u, Some(inb)),
        _ => (tag, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ss2022_key_is_deterministic_and_exact_len() {
        let k16 = derive_ss2022_user_key("secret-pass", 16, "inb-1");
        let k32 = derive_ss2022_user_key("secret-pass", 32, "inb-1");
        assert_eq!(B64.decode(&k16).unwrap().len(), 16);
        assert_eq!(B64.decode(&k32).unwrap().len(), 32);
        assert_eq!(k16, derive_ss2022_user_key("secret-pass", 16, "inb-1"));
        assert_ne!(k16, derive_ss2022_user_key("secret-pass", 16, "inb-2"));
    }

    #[test]
    fn ct_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }
}
