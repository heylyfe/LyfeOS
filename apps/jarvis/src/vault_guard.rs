use regex::RegexSet;
use std::{collections::BTreeMap, sync::OnceLock};

const SECRET_FOLDERS: &[&str] = &["private", "secrets", ".secrets"];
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

pub fn normalize_exclude(entry: &str) -> Option<String> {
    let trimmed = entry.trim().replace('\\', "/");
    let trimmed = trimmed.trim_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_lowercase())
    }
}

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

pub fn frontmatter_hidden(properties: &BTreeMap<String, String>) -> bool {
    let is = |key: &str, value: &str| {
        properties
            .get(key)
            .is_some_and(|v| v.trim().eq_ignore_ascii_case(value))
    };
    is("private", "true") || is("ai", "false")
}

pub fn content_hidden(text: &str) -> bool {
    secret_patterns().is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_matches_vault_mcp_path_and_content_rules() {
        let exclude = vec![normalize_exclude("Journal\\").unwrap()];
        for path in [
            "passwords.md",
            "Work/API-Keys.md",
            "private/a.md",
            "x/Secrets/b.md",
            "my .env notes.md",
            "Journal/day.md",
            "journal",
        ] {
            assert!(path_hidden(path, &exclude), "{path}");
        }
        for path in [
            "Projects/LyfeOS.md",
            "Design tokens.md",
            "Journaling tips.md",
            "Privacy policy.md",
        ] {
            assert!(!path_hidden(path, &exclude), "{path}");
        }
        for text in [
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            "AKIAABCDEFGHIJKLMNOP",
            "key sk-ant-api03-abcdefghijklmnopqrstuv",
            "Password: correct-horse",
            "api_key = 1234567890ab",
        ] {
            assert!(content_hidden(text), "{text}");
        }
        for text in [
            "max_tokens: 2048",
            "the password is in my manager",
            "secret: true",
            "sk-short",
        ] {
            assert!(!content_hidden(text), "{text}");
        }
    }

    #[test]
    fn guard_matches_frontmatter_opt_out() {
        let mut properties = BTreeMap::new();
        assert!(!frontmatter_hidden(&properties));
        properties.insert("ai".into(), "False".into());
        assert!(frontmatter_hidden(&properties));
        let mut properties = BTreeMap::new();
        properties.insert("private".into(), "true".into());
        assert!(frontmatter_hidden(&properties));
    }
}
