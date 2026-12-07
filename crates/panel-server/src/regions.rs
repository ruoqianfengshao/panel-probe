/// Normalize an ISO 3166-1 alpha-2 region code used by nodes.
pub fn normalize_region_code(raw: &str) -> String {
    let code = raw.trim().to_ascii_uppercase();
    match code.as_str() {
        "UK" => "GB".to_string(),
        "EL" => "GR".to_string(),
        _ => code,
    }
}

/// Derive a flag emoji from an ISO 3166-1 alpha-2 region code.
pub fn flag_emoji(raw: &str) -> String {
    let code = normalize_region_code(raw);
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return String::new();
    }
    code.bytes()
        .filter_map(|b| char::from_u32(0x1F1E6 + u32::from(b - b'A')))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_codes_and_derives_flags() {
        assert_eq!(normalize_region_code(" hk "), "HK");
        assert_eq!(normalize_region_code("uk"), "GB");
        assert_eq!(flag_emoji("HK"), "🇭🇰");
        assert_eq!(flag_emoji("us"), "🇺🇸");
        assert_eq!(flag_emoji(""), "");
        assert_eq!(flag_emoji("HKG"), "");
    }
}
