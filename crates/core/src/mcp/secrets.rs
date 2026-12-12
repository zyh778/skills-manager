/// 判断环境变量或请求头键名是否可能包含敏感密钥
pub fn is_sensitive_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    const PATTERNS: &[&str] = &[
        "KEY",
        "TOKEN",
        "SECRET",
        "PASS",
        "AUTH",
        "BEARER",
        "COOKIE",
        "CREDENTIAL",
        "PRIVATE",
        "SIGNING",
        "PAT",
        "JWT",
    ];
    PATTERNS.iter().any(|p| upper.contains(p))
}

/// 对敏感值进行安全脱敏展示（保留少量前后缀辨识，避免录屏或截屏泄露）
pub fn mask_value_if_sensitive(key: &str, value: &str, mask_enabled: bool) -> String {
    if !mask_enabled || !is_sensitive_key(key) {
        return value.to_string();
    }
    let chars: Vec<char> = value.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 3..].iter().collect();
    format!("{prefix}••••••{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_sensitive_env_keys_only() {
        assert!(is_sensitive_key("OPENAI_API_KEY"));
        assert!(is_sensitive_key("Authorization"));
        assert!(!is_sensitive_key("LOG_LEVEL"));

        assert_eq!(
            mask_value_if_sensitive("OPENAI_API_KEY", "sk-1234567890abcd", true),
            "sk-••••••bcd"
        );
        assert_eq!(
            mask_value_if_sensitive("OPENAI_API_KEY", "sk-1234567890abcd", false),
            "sk-1234567890abcd"
        );
        assert_eq!(
            mask_value_if_sensitive("LOG_LEVEL", "debug", true),
            "debug"
        );
    }
}
