/// Email/phone normalization + validation, ported 1:1 from the original.

pub fn clean_email(email: &str) -> String {
    email.trim().to_lowercase()
}

pub fn normalize_phone(raw: &str) -> Option<String> {
    let cleaned = raw.trim();
    let digits: String = cleaned.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 7 || digits.len() > 15 {
        return None;
    }
    if cleaned.starts_with('+') {
        Some(format!("+{digits}"))
    } else {
        Some(digits)
    }
}

/// Exact port of the original EMAIL_REGEX (JS):
/// [a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*\.[a-zA-Z]{2,}
pub fn is_valid_email(email: &str) -> bool {
    is_valid_email_re().is_match(email)
}

fn is_valid_email_re() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(
        r"^[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*\.[a-zA-Z]{2,}$"
    ).unwrap())
}

pub fn email_re() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(
        r#"[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*\.[a-zA-Z]{2,}"#
    ).unwrap())
}

/// Obfuscated-email patterns, ported 1:1 (case-insensitive).
pub fn obfuscated_email_res() -> &'static Vec<regex::Regex> {
    static RES: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    RES.get_or_init(|| [
        r"(?i)([a-zA-Z0-9._%+-]+)\s*\[?at\]?\s*([a-zA-Z0-9.-]+)\s*\[?dot\]?\s*([a-zA-Z]{2,})",
        r"(?i)([a-zA-Z0-9._%+-]+)\s*\(at\)\s*([a-zA-Z0-9.-]+)\s*\(dot\)\s*([a-zA-Z]{2,})",
        r"(?i)([a-zA-Z0-9._%+-]+)\s*@\s*([a-zA-Z0-9.-]+)\s*dot\s*([a-zA-Z]{2,})",
        r"(?i)([a-zA-Z0-9._%+-]+)\s*\[@\]\s*([a-zA-Z0-9.-]+)\s*\[.\]+\s*([a-zA-Z]{2,})",
    ].iter().map(|p| regex::Regex::new(p).unwrap()).collect())
}

pub fn phone_patterns() -> &'static Vec<regex::Regex> {
    static RES: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    RES.get_or_init(|| [
        r"\+\d{1,3}[-.\s]?\(?\d{1,4}\)?[-.\s]?\d{1,4}[-.\s]?\d{1,9}",
        r"\(?\d{3}\)?[-.\s]?\d{3}[-.\s]?\d{4}",
    ].iter().map(|p| regex::Regex::new(p).unwrap()).collect())
}

pub fn is_external_domain(hostname: &str, source_hostname: &str) -> bool {
    if hostname.is_empty() || hostname == source_hostname {
        return false;
    }
    if hostname.ends_with(&format!(".{source_hostname}")) {
        return false;
    }
    true
}
