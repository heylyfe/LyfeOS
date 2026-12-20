use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

use crate::history::SensitiveKind;

pub(crate) fn classify(text: &str) -> Option<SensitiveKind> {
    if password_manager_format(text) {
        return Some(SensitiveKind::PasswordManagerFormat);
    }
    if private_key(text) {
        return Some(SensitiveKind::PrivateKey);
    }
    if credential_assignment(text) {
        return Some(SensitiveKind::CredentialAssignment);
    }
    if token_like(text) {
        return Some(SensitiveKind::TokenLikeString);
    }
    None
}

fn password_manager_format(text: &str) -> bool {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    let lowercase = trimmed.to_lowercase();
    if lowercase.contains("<keyfile")
        && (lowercase.contains("<root>") || lowercase.contains("<databasename>"))
    {
        return true;
    }
    if lowercase.contains("\"fields\"")
        && lowercase.contains("\"designation\"")
        && lowercase.contains("\"password\"")
        && trimmed.contains("***")
    {
        return true;
    }
    if let Some(header) = trimmed.lines().find(|line| !line.trim().is_empty()) {
        let header = header.to_lowercase();
        if header.contains("password")
            && ["username", "user name", "login", "title", "url"]
                .iter()
                .any(|field| header.contains(field))
            && header.contains(',')
        {
            return true;
        }
    }
    serde_json::from_str::<Value>(trimmed)
        .map(|value| json_contains_credentials(&value))
        .unwrap_or(false)
}

fn json_contains_credentials(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            let has_password = map
                .get("password")
                .and_then(Value::as_str)
                .map(|password| !password.is_empty())
                .unwrap_or(false);
            let has_identity = ["username", "login", "title", "url", "notes"]
                .iter()
                .any(|key| map.contains_key(*key));
            (has_password && has_identity) || map.values().any(json_contains_credentials)
        }
        Value::Array(values) => values.iter().any(json_contains_credentials),
        _ => false,
    }
}

fn private_key(text: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----").expect("valid regex")
        })
        .is_match(text)
}

fn credential_assignment(text: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(
                r#"(?im)\b(?:password|passwd|pwd|secret|token|api[_-]?key|access[_-]?key|client[_-]?secret|aws_secret_access_key)\b[\"']?\s*[:=]\s*[\"']?[^\s,\"';=]{1,}"#,
            )
            .expect("valid regex")
        })
        .is_match(text)
        || authorization_header(text)
}

fn authorization_header(text: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| {
            Regex::new(r"(?i)\bauthorization\s*:\s*(?:bearer|basic)\s+[a-z0-9+/_=.~-]{8,}")
                .expect("valid regex")
        })
        .is_match(text)
}

fn token_like(text: &str) -> bool {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            [
                r"\b(?:gh[pousr]_[a-zA-Z0-9]{20,}|github_pat_[a-zA-Z0-9_]{20,})\b",
                r"\bxox[baprs]-[a-zA-Z0-9-]{10,}",
                r"\bAKIA[A-Z0-9]{16}\b",
                r"\bAIza[0-9A-Za-z_-]{35}\b",
                r"\b(?:sk|rk)_(?:live|test)_[0-9A-Za-z]{16,}",
                r"\bsk-[0-9A-Za-z_-]{20,}",
                r"\beyJ[a-zA-Z0-9_-]{8,}\.[a-zA-Z0-9_-]{8,}\.[a-zA-Z0-9_-]{8,}\b",
            ]
            .iter()
            .map(|pattern| Regex::new(pattern).expect("valid regex"))
            .collect()
        })
        .iter()
        .any(|pattern| pattern.is_match(text))
        || high_entropy_token(text)
}

fn high_entropy_token(text: &str) -> bool {
    text.split(|character: char| {
        character.is_whitespace()
            || matches!(
                character,
                '\'' | '"' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}'
            )
    })
    .map(|candidate| {
        candidate.trim_matches(|character: char| {
            !character.is_ascii_alphanumeric() && !matches!(character, '+' | '/' | '_' | '-' | '=')
        })
    })
    .filter(|candidate| candidate.len() >= 32 && candidate.len() <= 4096)
    .any(|candidate| {
        let has_letter = candidate
            .chars()
            .any(|character| character.is_ascii_alphabetic());
        let has_digit = candidate
            .chars()
            .any(|character| character.is_ascii_digit());
        if !has_letter || !has_digit {
            return false;
        }
        let has_mixed_case = candidate
            .chars()
            .any(|character| character.is_ascii_lowercase())
            && candidate
                .chars()
                .any(|character| character.is_ascii_uppercase());
        let is_hex = candidate.bytes().all(|byte| byte.is_ascii_hexdigit());
        let entropy = shannon_entropy(candidate);
        (has_mixed_case && entropy >= 3.5)
            || (is_hex && entropy >= 3.5)
            || (candidate.len() >= 40 && entropy >= 4.0)
    })
}

fn shannon_entropy(value: &str) -> f64 {
    let mut counts = [0_u32; 256];
    for byte in value.bytes() {
        counts[byte as usize] += 1;
    }
    let length = value.len() as f64;
    counts
        .iter()
        .filter(|count| **count > 0)
        .map(|count| {
            let probability = *count as f64 / length;
            -probability * probability.log2()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::shannon_entropy;

    #[test]
    fn entropy_distinguishes_repeated_and_varied_tokens() {
        assert_eq!(shannon_entropy("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), 0.0);
        assert!(shannon_entropy("aB3dE5fG7hJ9kL2mN4pQ6rS8tV1wX0yZ") > 3.5);
    }
}
