//! "What's eating my GPU?", from Windows' own counters.

use crate::quick_answers::asked;
use jarvis_core::diagnostics::{gpu_processes, GpuProcess};
use lyfe_voice::contract::Language::{self, English, French};

pub(crate) fn answer(text: &str) -> Option<(String, Language)> {
    let language = question(text)?;
    Some((words(gpu_processes().as_deref(), language), language))
}

fn question(text: &str) -> Option<Language> {
    let said = asked(text);
    for (starts, things, language) in [
        (
            &["what is eating ", "what is using ", "what uses "][..],
            &[
                "gpu",
                "graphics card",
                "vram",
                "gpu memory",
                "graphics memory",
            ][..],
            English,
        ),
        (
            &[
                "qu'est-ce qui utilise ",
                "qu'est-ce qui prend ",
                "qui utilise ",
                "qui prend ",
            ],
            &["gpu", "carte graphique", "vram", "mémoire graphique"],
            French,
        ),
    ] {
        if let Some(rest) = starts.iter().find_map(|start| said.strip_prefix(start)) {
            let thing = [
                "my ",
                "the ",
                "all my ",
                "ma ",
                "mon ",
                "la ",
                "le ",
                "toute ma ",
            ]
            .iter()
            .find_map(|word| rest.strip_prefix(word))
            .unwrap_or(rest);
            return things.contains(&thing).then_some(language);
        }
    }
    None
}

/// The three biggest. Less than 0.1 GB is not worth a word.
fn words(processes: Option<&[GpuProcess]>, language: Language) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let french = language == French;
    let Some(processes) = processes else {
        return if french {
            "Je n'arrive pas à lire la mémoire graphique."
        } else {
            "I can't read the graphics memory."
        }
        .into();
    };
    let biggest: Vec<String> = processes
        .iter()
        .map(|process| (process, process.dedicated_bytes as f64 / GB))
        .filter(|(_, size)| *size >= 0.1)
        .take(3)
        .map(|(process, size)| {
            let name = match process.name.as_deref() {
                Some("llama-server.exe") if french => "le modèle de langage",
                Some("llama-server.exe") => "the language model",
                Some(name) => name.strip_suffix(".exe").unwrap_or(name),
                None if french => "un processus de Windows",
                None => "a Windows process",
            };
            if french {
                format!("{name}, {} Go", format!("{size:.1}").replace('.', ","))
            } else {
                format!("{name}, {size:.1} GB")
            }
        })
        .collect();
    match (biggest.is_empty(), french) {
        (true, true) => "Presque rien n'utilise la mémoire graphique.".into(),
        (true, false) => "Almost nothing uses the graphics memory.".into(),
        (false, true) => format!("Mémoire graphique : {}.", biggest.join(" ; ")),
        (false, false) => format!("Graphics memory: {}.", biggest.join("; ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_is_known_and_other_talk_is_not() {
        for (text, language) in [
            ("What's eating my GPU?", Some(English)),
            ("Jarvis, what is using my VRAM please?", Some(English)),
            ("what is using the graphics card", Some(English)),
            ("Qu'est-ce qui utilise ma carte graphique ?", Some(French)),
            ("what is using my desk", None),
            ("what is a gpu", None),
        ] {
            assert_eq!(question(text), language, "{text}");
        }
    }

    #[test]
    fn the_three_biggest_are_named() {
        let process = |name: Option<&str>, megabytes: u64| GpuProcess {
            name: name.map(str::to_string),
            pid: 1,
            dedicated_bytes: megabytes * 1024 * 1024,
        };
        let found = [
            process(Some("game.exe"), 6144),
            process(Some("llama-server.exe"), 2048),
            process(None, 512),
            process(Some("chrome.exe"), 300),
        ];
        assert_eq!(
            words(Some(&found), English),
            "Graphics memory: game, 6.0 GB; the language model, 2.0 GB; a Windows process, 0.5 GB."
        );
        assert_eq!(
            words(Some(&found[1..2]), French),
            "Mémoire graphique : le modèle de langage, 2,0 Go."
        );
        assert!(words(Some(&[process(None, 5)]), English).contains("Almost nothing"));
        assert!(words(None, English).contains("can't"));
    }
}
