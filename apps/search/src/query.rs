//! Query parsing: plain text, quoted phrases, path hints and Everything
//! syntax pass-through. Kept independent from the UI so the same rules apply
//! to any future caller.

/// A parsed query. Cheap to build; tokens are lowercased once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    raw: String,
    tokens: Vec<String>,
    path_hint: bool,
    everything_syntax: bool,
}

impl Query {
    pub fn parse(raw: &str) -> Self {
        let raw = raw.trim().to_string();
        let tokens = tokenize(&raw);
        let path_hint = looks_like_path(&raw);
        let everything_syntax = !path_hint && looks_like_everything_syntax(&tokens);
        Self {
            raw,
            tokens,
            path_hint,
            everything_syntax,
        }
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }

    /// True when the input should be treated as a filesystem path first.
    pub fn is_path_hint(&self) -> bool {
        self.path_hint
    }

    /// True when the user typed Everything operators (`ext:`, `dm:`, `|`, ...).
    pub fn has_everything_syntax(&self) -> bool {
        self.everything_syntax
    }

    /// Tokens used for local (app/settings/recent) matching: Everything
    /// modifiers are reduced to their value (`ext:zip` -> `zip`) and empty
    /// modifiers are dropped. Wildcards are removed.
    pub fn local_tokens(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.tokens.len());
        for token in &self.tokens {
            let value = match split_modifier(token) {
                Some(value) => value.to_string(),
                None => token.clone(),
            };
            if value.contains(['*', '?']) {
                // A wildcard pattern still means "these literals in order":
                // `chr*me` -> `chr`, `me`. Each part must match.
                for part in value.split(['*', '?']).filter(|p| !p.is_empty()) {
                    out.push(part.to_string());
                }
            } else if !value.is_empty() {
                out.push(value);
            }
        }
        out
    }

    /// The raw query with surrounding quotes removed, for path resolution.
    pub fn path_candidate(&self) -> &str {
        self.raw.trim_matches('"')
    }
}

/// Split on whitespace, honoring double quotes. Quotes are removed and the
/// quoted span stays one token.
fn tokenize(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in raw.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    tokens.push(current.to_lowercase());
                    current = String::new();
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current.to_lowercase());
    }
    tokens
}

fn is_drive_prefix(head: &str, rest: &str) -> bool {
    head.len() == 1
        && head.chars().all(|c| c.is_ascii_alphabetic())
        && (rest.starts_with('\\') || rest.starts_with('/'))
}

/// `ext:zip` -> Some("zip"), `c:\tmp` -> None, `file:` -> Some("").
fn split_modifier(token: &str) -> Option<&str> {
    let (head, rest) = token.split_once(':')?;
    if head.is_empty()
        || head.len() > 12
        || !head.chars().all(|c| c.is_ascii_alphabetic())
        || is_drive_prefix(head, rest)
        || rest.starts_with("//")
    {
        return None;
    }
    Some(rest)
}

fn looks_like_path(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    let unquoted = raw.trim_matches('"');
    let bytes = unquoted.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return true;
    }
    if unquoted.starts_with(r"\\") || unquoted.starts_with('/') {
        return true;
    }
    let first = unquoted.split_whitespace().next().unwrap_or("");
    if first == "." || first == ".." || first.starts_with("./") || first.starts_with("../") {
        return true;
    }
    // A backslash anywhere is a strong Windows path signal, except in a
    // quoted Everything filter value which is still a path anyway.
    unquoted.contains('\\')
}

fn looks_like_everything_syntax(tokens: &[String]) -> bool {
    tokens.iter().any(|token| {
        if token.contains('*') || token.contains('?') {
            return true;
        }
        if matches!(token.as_str(), "|" | "!" | "<" | ">") {
            return true;
        }
        match token.split_once(':') {
            Some((head, rest)) => {
                !head.is_empty()
                    && head.len() <= 12
                    && head.chars().all(|c| c.is_ascii_alphabetic())
                    && !is_drive_prefix(head, rest)
                    && !rest.starts_with("//")
            }
            None => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_and_lowercases() {
        let q = Query::parse("  Chrome  Report ");
        assert_eq!(q.tokens(), &["chrome", "report"]);
        assert_eq!(q.raw(), "Chrome  Report");
    }

    #[test]
    fn quoted_tokens_stay_together() {
        let q = Query::parse(r#"annual "my report" pdf"#);
        assert_eq!(q.tokens(), &["annual", "my report", "pdf"]);
    }

    #[test]
    fn drive_path_is_a_path_hint_not_a_modifier() {
        let q = Query::parse(r"C:\Users\me");
        assert!(q.is_path_hint());
        assert!(!q.has_everything_syntax());
        assert_eq!(q.local_tokens(), vec![r"c:\users\me"]);
    }

    #[test]
    fn unc_and_relative_paths_are_hints() {
        assert!(Query::parse(r"\\server\share").is_path_hint());
        assert!(Query::parse(r".\build").is_path_hint());
        assert!(Query::parse("..").is_path_hint());
        assert!(!Query::parse("chrome").is_path_hint());
    }

    #[test]
    fn everything_modifiers_are_detected_and_stripped_locally() {
        let q = Query::parse("report ext:pdf dm:today");
        assert!(q.has_everything_syntax());
        assert!(!q.is_path_hint());
        assert_eq!(q.local_tokens(), vec!["report", "pdf", "today"]);
    }

    #[test]
    fn empty_modifier_is_dropped_locally() {
        let q = Query::parse("file:");
        assert!(q.has_everything_syntax());
        assert!(q.local_tokens().is_empty());
    }

    #[test]
    fn wildcards_mark_syntax_and_are_split_locally() {
        let q = Query::parse("chr*me");
        assert!(q.has_everything_syntax());
        assert_eq!(q.local_tokens(), vec!["chr", "me"]);
    }

    #[test]
    fn url_is_not_a_path_hint() {
        // `https://` contains slashes but starts with a scheme, so it is not a
        // filesystem path. It is also not Everything syntax.
        let q = Query::parse("https://example.com");
        assert!(!q.is_path_hint());
        assert!(!q.has_everything_syntax());
    }

    #[test]
    fn empty_query_is_empty() {
        let q = Query::parse("   ");
        assert!(q.is_empty());
        assert!(q.tokens().is_empty());
    }
}
