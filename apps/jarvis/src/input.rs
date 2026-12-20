use std::fmt::{Display, Formatter};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Unknown,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::English => "en",
            Self::French => "fr",
        }
    }

    pub fn is_supported(self) -> bool {
        matches!(self, Self::English | Self::French)
    }
}

impl Display for Language {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessedInput {
    pub text: String,
    pub language: Language,
}

#[derive(Clone, Debug)]
pub struct InputProcessor {
    max_chars: usize,
}

impl Default for InputProcessor {
    fn default() -> Self {
        Self { max_chars: 4096 }
    }
}

impl InputProcessor {
    pub fn process(&self, raw: &str) -> Result<ProcessedInput> {
        self.process_with_hint(raw, None)
    }

    pub fn process_with_hint(
        &self,
        raw: &str,
        language_hint: Option<Language>,
    ) -> Result<ProcessedInput> {
        if raw.chars().any(|ch| ch.is_control() && !ch.is_whitespace()) {
            return Err(CoreError::InvalidInput(
                "Input contains unsupported control characters".to_string(),
            ));
        }
        let text = raw.trim().to_string();
        if text.is_empty() {
            return Err(CoreError::InvalidInput("Input is empty".to_string()));
        }
        if text.chars().count() > self.max_chars {
            return Err(CoreError::InvalidInput(format!(
                "Input exceeds the {} character limit",
                self.max_chars
            )));
        }
        let language = match language_hint {
            Some(Language::Unknown) | None => detect_language(&text),
            Some(language) => language,
        };
        Ok(ProcessedInput { text, language })
    }
}

fn detect_language(text: &str) -> Language {
    let lower = text.to_lowercase();
    let words = lower
        .split(|ch: char| !ch.is_alphabetic() && ch != '\'')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    let french_markers = [
        "le", "la", "les", "des", "une", "pour", "avec", "dans", "est", "je", "nous",
        "vous", "ouvre", "ouvrir", "cherche", "recherche", "rechercher", "trouve", "crée", "creer", "créer", "dossier",
        "fichier", "utilisation", "mémoire", "bonjour", "merci", "comment", "pourquoi",
        "quel", "quelle", "quels", "quelles",
    ];
    let english_markers = [
        "the", "and", "for", "with", "please", "open", "find", "search", "create", "folder",
        "file", "what", "how", "why", "hello", "show", "usage", "memory", "inspect",
    ];
    let french = words
        .iter()
        .filter(|word| french_markers.contains(word))
        .count()
        + lower.chars().filter(|ch| "àâçéèêëîïôûùüÿœ".contains(*ch)).count();
    let english = words
        .iter()
        .filter(|word| english_markers.contains(word))
        .count();
    if french > english {
        Language::French
    } else if english > french {
        Language::English
    } else {
        Language::Unknown
    }
}
