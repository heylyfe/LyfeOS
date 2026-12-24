//! The first screen: an ASCII rose that blooms, then four calm questions
//! (language, theme, code colours, startup picture). Answers are saved once, per user, in
//! Setup's own `data` folder, which uninstall keeps unless asked.

use design_tokens::pets;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use design_tokens::ui::bloom;
use design_tokens::ui::startup::Startup;

const FRAME_TIME: Duration = Duration::from_micros(1_000_000 / bloom::FPS as u64);

/// How the rose may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// Animate. Off for reduced motion: only the open rose is drawn.
    pub motion: bool,
    /// ANSI colours and cursor moves work in this console.
    pub ansi: bool,
    /// The console window's columns and rows; the rose grows to fit.
    pub size: (usize, usize),
}

/// The Bloom startup (see `bloom.rs`): about twelve seconds at 24 fps, drawn in
/// place, ending with the title on the top row so the questions follow it
/// as one page. `skip` is polled every frame: a key press jumps to the end.
/// Reduced motion or a plain console: the open rose once, then the title.
pub fn bloom(out: &mut dyn Write, look: Look, skip: &mut dyn FnMut() -> bool) {
    if !(look.motion && look.ansi) {
        let canvas = bloom::Frame::fit(look.size.0, look.size.1);
        let _ = write!(out, "{}", bloom::render(&bloom::still(&canvas), look.ansi));
        if look.ansi {
            let title = bloom::render(&Startup::Bloom.title_frame(canvas.w), true);
            let _ = writeln!(out, "\n{title}");
        } else {
            // Plain consoles (and screen readers) get the words, not the
            // big letters.
            let [a, b, c] = bloom::TITLE_LINES;
            let _ = writeln!(out, "\n{a} {b}\n{c}\n");
        }
        let _ = out.flush();
        return;
    }
    let canvas = bloom::Frame::fit(look.size.0, look.size.1);
    let h = canvas.h;
    // Make room (scrolling if needed) and hide the cursor while drawing.
    let _ = write!(out, "\x1b[?25l{}", "\n".repeat(h));
    let frames = (bloom::END * bloom::FPS as f32).ceil() as u32;
    let start = std::time::Instant::now();
    for i in 0..=frames {
        let t = if i == frames || (i > 0 && skip()) {
            bloom::END
        } else {
            i as f32 / bloom::FPS as f32
        };
        let _ = write!(
            out,
            "\x1b[{h}A{}",
            bloom::render(&bloom::at(&canvas, t), true)
        );
        let _ = out.flush();
        if t >= bloom::END {
            break;
        }
        // Keep to the clock, never faster than 24 fps.
        let due = FRAME_TIME * (i + 1);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
    }
    // The title is now at the top: drop the empty rows under it and carry
    // on writing right below, as one page.
    let _ = write!(out, "\x1b[{}A\x1b[J\n\x1b[?25h", h - bloom::TITLE_H);
    let _ = out.flush();
}

/// What the welcome screen asks, saved as `preferences.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    pub format: String,
    /// `en` or `fr`.
    pub language: String,
    /// Same values as Settings' `appearance.theme`.
    pub theme: String,
    /// `theme` (match the theme's syntax colours), `high-contrast` or `plain`.
    pub code_colours: String,
    pub reduced_motion: bool,
    /// The picture at the first sign-in, a `Startup`'s id.
    pub startup: String,
    /// A pet's id, or `none`. Asked after the others, see `companion.rs`.
    pub companion: String,
}

pub const PREFS_FORMAT: &str = "lyfeos-preferences-v1";

const LANGS: [(&str, &str); 2] = [("en", "English"), ("fr", "Français")];
const THEMES: [&str; 4] = ["system", "light", "dark", "high-contrast"];
const CODE: [&str; 3] = ["theme", "high-contrast", "plain"];

/// The later questions and their choices, per language.
fn words(lang: &str) -> [&'static str; 13] {
    if lang == "fr" {
        [
            "Thème ?",
            "Comme Windows",
            "Clair",
            "Sombre",
            "Contraste élevé",
            "Couleurs du code ?",
            "Comme le thème",
            "Contraste élevé",
            "Sans couleur",
            "Quelle image à votre première connexion ?",
            "Bloom, une rose qui s'ouvre",
            "Dream, une lune au-dessus des nuages",
            "Cat, un chat roux",
        ]
    } else {
        [
            "Theme?",
            "Match Windows",
            "Light",
            "Dark",
            "High contrast",
            "Code colours?",
            "Match the theme",
            "High contrast",
            "Plain text",
            "Which picture greets you at your first sign-in?",
            "Bloom, a rose that opens",
            "Dream, a moon over the clouds",
            "Cat, a ginger cat",
        ]
    }
}

/// Reads `1`..`n` from `answer`. Empty, unreadable or out of range means
/// the first choice: the welcome screen never blocks.
pub fn choice(answer: Option<String>, n: usize) -> usize {
    answer
        .and_then(|a| a.trim().parse::<usize>().ok())
        .filter(|i| (1..=n).contains(i))
        .map_or(0, |i| i - 1)
}

/// Asks the four questions. `ask` shows its text and returns the answer.
pub fn questions(
    say: &mut dyn FnMut(&str),
    ask: &mut dyn FnMut(&str) -> Option<String>,
    reduced_motion: bool,
) -> Prefs {
    say("Language / Langue");
    for (i, (_, name)) in LANGS.iter().enumerate() {
        say(&format!("  {}. {name}", i + 1));
    }
    let language = LANGS[choice(ask("(Enter = 1)"), LANGS.len())].0;
    let w = words(language);

    say(&format!("\n{}", w[0]));
    for (i, label) in w[1..5].iter().enumerate() {
        say(&format!("  {}. {label}", i + 1));
    }
    let theme = THEMES[choice(ask("(Enter = 1)"), THEMES.len())];

    say(&format!("\n{}", w[5]));
    for (i, label) in w[6..9].iter().enumerate() {
        say(&format!("  {}. {label}", i + 1));
    }
    let code = CODE[choice(ask("(Enter = 1)"), CODE.len())];

    say(&format!("\n{}", w[9]));
    for (i, label) in w[10..].iter().enumerate() {
        say(&format!("  {}. {label}", i + 1));
    }
    let startup = Startup::ALL[choice(ask("(Enter = 1)"), Startup::ALL.len())];
    say("");

    Prefs {
        format: PREFS_FORMAT.into(),
        language: language.into(),
        theme: theme.into(),
        code_colours: code.into(),
        reduced_motion,
        startup: startup.id().into(),
        companion: pets::DEFAULT.into(),
    }
}

/// Writes `prefs` once. An existing file is left alone (Settings owns it
/// after the first run).
pub fn save(path: &Path, prefs: &Prefs) -> std::io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(prefs).expect("plain struct"),
    )?;
    std::fs::rename(&tmp, path)
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
        .map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_ends_on_the_title_and_skips() {
        // Reduced motion and plain consoles get the open rose once, no escapes.
        let mut out = Vec::new();
        let plain = Look {
            motion: false,
            ansi: false,
            size: (0, 0),
        };
        bloom(&mut out, plain, &mut || false);
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains('\x1b') && text.contains("Welcome to LyfeOS"));
        assert!(text.contains('@'));
        // Reduced motion with colour: the still rose, then the big title.
        let mut out = Vec::new();
        let still = Look {
            motion: false,
            ansi: true,
            size: (120, 30),
        };
        bloom(&mut out, still, &mut || false);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Welcome to") && text.contains("##########"));
        // A key press after the first frame jumps to the title: two frames.
        let mut out = Vec::new();
        let look = Look {
            motion: true,
            ansi: true,
            size: (120, 30),
        };
        bloom(&mut out, look, &mut || true);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches(&format!("\x1b[{}A", bloom::MIN.1)).count(), 2);
        assert!(text.ends_with("\x1b[J\n\x1b[?25h"));
        assert!(text.contains("\x1b[?25l"));
    }

    #[test]
    fn questions_default_to_the_first_choice_and_speak_french() {
        let mut answers = ["2", "", "9", "3"].map(|s| Some(s.to_owned())).into_iter();
        let mut said = Vec::new();
        let prefs = questions(
            &mut |s| said.push(s.to_owned()),
            &mut |_| answers.next().flatten(),
            true,
        );
        assert_eq!(
            (
                prefs.language.as_str(),
                prefs.theme.as_str(),
                prefs.code_colours.as_str()
            ),
            ("fr", "system", "theme")
        );
        assert_eq!(prefs.startup, "cat");
        assert!(said.iter().any(|s| s.contains("Thème")));
        // Closed input still finishes with defaults.
        let prefs = questions(&mut |_| {}, &mut |_| None, false);
        assert_eq!((&*prefs.language, &*prefs.startup), ("en", "bloom"));
    }

    #[test]
    fn preferences_are_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup/data/preferences.json");
        let prefs = questions(&mut |_| {}, &mut |_| None, false);
        assert!(save(&path, &prefs).unwrap());
        let mut other = prefs.clone();
        other.theme = "dark".into();
        assert!(!save(&path, &other).unwrap());
        let read: Prefs = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read, prefs);
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
    }
}
