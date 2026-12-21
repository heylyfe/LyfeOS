//! What agents may see. A note is hidden when its path looks secret, it is
//! in the owner's exclude list, its front matter opts out, or its text
//! contains something that looks like a credential. Hidden notes behave as
//! if they did not exist: they never appear in search, lists or links.

use regex::RegexSet;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Folder names that are always hidden (compared case-insensitively).
const SECRET_FOLDERS: &[&str] = &["private", "secrets", ".secrets"];

/// File-name fragments that are always hidden (case-insensitive).
const SECRET_NAME_PARTS: &[&str] = &[
    "secret",
    "password",
    "passwd",
    "credential",
    "apikey",
    "api-key",
    "api_key",
    ".env",
    "recovery-code",
    "recovery code",
    "seed-phrase",
    "seed phrase",
    "2fa",
];

fn secret_patterns() -> &'static RegexSet {
    static SET: OnceLock<RegexSet> = OnceLock::new();
    SET.get_or_init(|| {
        RegexSet::new([
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
            r"\bAKIA[0-9A-Z]{16}\b",
            r"\b(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}",
            r"\bgithub_pat_[A-Za-z0-9_]{30,}",
            r"\bsk-[A-Za-z0-9_\-]{20,}",
            r"\bxox[abprs]-[A-Za-z0-9-]{10,}",
            r"\bAIza[0-9A-Za-z_\-]{35}",
            r"(?i)\b(password|passwd|pwd|api[_ -]?key|secret|token)\s*[:=]\s*\S{8,}",
        ])
        .expect("secret patterns compile")
    })
}

/// Normalise an exclude entry to a lowercase `/`-separated prefix.
pub fn normalize_exclude(entry: &str) -> Option<String> {
    let trimmed = entry.trim().replace('\\', "/");
    let trimmed = trimmed.trim_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_lowercase())
    }
}

/// Path rules only (cheap, no file read).
pub fn path_hidden(rel_path: &str, exclude: &[String]) -> bool {
    let lower = rel_path.to_lowercase();
    for prefix in exclude {
        if lower == *prefix
            || lower
                .strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        {
            return true;
        }
    }
    let mut parts: Vec<&str> = lower.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    if parts.iter().any(|dir| SECRET_FOLDERS.contains(dir)) {
        return true;
    }
    SECRET_NAME_PARTS.iter().any(|part| name.contains(part))
}

/// Front-matter opt-out: `private: true` or `ai: false`.
pub fn frontmatter_hidden(properties: &BTreeMap<String, String>) -> bool {
    let is = |key: &str, value: &str| {
        properties
            .get(key)
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(value))
    };
    is("private", "true") || is("ai", "false")
}

/// Text that looks like it contains a credential.
pub fn content_hidden(text: &str) -> bool {
    secret_patterns().is_match(text)
}
