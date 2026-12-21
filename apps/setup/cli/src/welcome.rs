//! The first screen: an ASCII rose that blooms, then three calm questions
//! (language, theme, code colours). Answers are saved once, per user, in
//! Setup's own `data` folder, which uninstall keeps unless asked.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// Bud to bloom. Bottom-aligned when drawn, so the stem stays put.
const FRAMES: [&str; 6] = [
    "          .
          |
          |
          |",
    "         (,)
          |
          |
          |",
    "         .-.
        ( @ )
         \\|/
          |
          |
          |",
    "        .-~-.
      .' .-. '.
     (  ( @ )  )
      '. '-' .'
        '-|-'
          |
     .-.  |
    (   '.|",
    "       .-~~~-.
     .'  .-.  '.
    /  .' @ '.  \\
   (  (  (_)  )  )
    \\  '.___.'  /
     '.       .'
       '-._.-'
          |
     .-.  |
    (   '.|  .-.
     '-._ | '   )
         '|_.-'
          |",
    "      .-~~~~~-.
    .'  .---.  '.
   /  .'  @  '.  \\
  (  (  (  _)  )  )
  (   \\  '._.'  /  )
   \\   '._   _.'  /
    '.    '~'   .'
      '-.,___,.-'
          |
     .-.  |
    (   '.|  .-.
     '-._ | '   )
         '|_.-'
          |",
];

const ROSE: &str = "\x1b[38;5;211m"; // pink, the "Bloom" preset in docs/DESIGN.md
const LEAF: &str = "\x1b[38;5;65m"; // moss green
const RESET: &str = "\x1b[0m";
const FRAME_TIME: Duration = Duration::from_millis(160);

/// How the rose may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// Animate. Off for reduced motion: only the open rose is drawn.
    pub motion: bool,
    /// ANSI colours and cursor moves work in this console.
    pub ansi: bool,
}

/// One frame as lines, padded at the top to the tallest frame's height.
fn frame(i: usize) -> Vec<&'static str> {
    let height = FRAMES.iter().map(|f| f.lines().count()).max().unwrap_or(0);
    let lines: Vec<&str> = FRAMES[i].lines().collect();
    let mut out = vec![""; height - lines.len()];
    out.extend(lines);
    out
}

/// Petals and bud are rose, the stem and leaves below them green.
fn paint(lines: &[&str], ansi: bool) -> String {
    let mut out = String::new();
    let stem = lines
        .iter()
        .position(|l| l.trim() == "|")
        .unwrap_or(lines.len());
    for (row, line) in lines.iter().enumerate() {
        if ansi {
            out.push_str("\x1b[2K"); // clear what the last frame left
            out.push_str(if row < stem { ROSE } else { LEAF });
            out.push_str(line);
            out.push_str(RESET);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// Draws the rose: frame by frame in place (about one second, 6 fps), or
/// just the open flower. `skip` is polled between frames: a key press jumps
/// straight to the open rose.
pub fn bloom(out: &mut dyn Write, look: Look, skip: &mut dyn FnMut() -> bool) {
    let last = FRAMES.len() - 1;
    let first = if look.motion && look.ansi { 0 } else { last };
    let height = frame(0).len();
    let mut i = first;
    while i <= last {
        if i > first {
            std::thread::sleep(FRAME_TIME);
            if skip() {
                i = last;
            }
            let _ = write!(out, "\x1b[{height}A"); // back to the top of the rose
        }
        let _ = write!(out, "{}", paint(&frame(i), look.ansi));
        let _ = out.flush();
        i += 1;
    }
    let _ = writeln!(out, "\n      Welcome to LyfeOS\n      Bienvenue\n");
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
}

pub const PREFS_FORMAT: &str = "lyfeos-preferences-v1";

const LANGS: [(&str, &str); 2] = [("en", "English"), ("fr", "Français")];
const THEMES: [&str; 4] = ["system", "light", "dark", "high-contrast"];
const CODE: [&str; 3] = ["theme", "high-contrast", "plain"];

/// The two later questions and their choices, per language.
fn words(lang: &str) -> [&'static str; 9] {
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
        ]
    }
}

/// Reads `1`..`n` from `answer`. Empty, unreadable or out of range means
/// the first choice: the welcome screen never blocks.
fn choice(answer: Option<String>, n: usize) -> usize {
    answer
        .and_then(|a| a.trim().parse::<usize>().ok())
        .filter(|i| (1..=n).contains(i))
        .map_or(0, |i| i - 1)
}

/// Asks the three questions. `ask` shows its text and returns the answer.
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
    say("");

    Prefs {
        format: PREFS_FORMAT.into(),
        language: language.into(),
        theme: theme.into(),
        code_colours: code.into(),
        reduced_motion,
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
    fn rose_frames_line_up_and_open_without_motion() {
        let h = frame(0).len();
        assert!((0..FRAMES.len()).all(|i| frame(i).len() == h));
        // Every frame keeps the stem on the same column, ASCII only.
        for f in FRAMES {
            assert!(f.is_ascii());
            assert_eq!(f.lines().last().unwrap().find('|'), Some(10), "{f}");
        }
        // Reduced motion and plain consoles get the open rose once, no escapes.
        let mut out = Vec::new();
        bloom(
            &mut out,
            Look {
                motion: false,
                ansi: false,
            },
            &mut || false,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains('\x1b'));
        assert!(text.contains(FRAMES[5].lines().next().unwrap()));
        assert!(!text.contains("(,)"));
        // With motion, every frame is drawn and redrawn in place.
        let mut out = Vec::new();
        bloom(
            &mut out,
            Look {
                motion: true,
                ansi: true,
            },
            &mut || false,
        );
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches(&format!("\x1b[{h}A")).count(), 5);
        // A key press after the first frame jumps to the open rose.
        let mut out = Vec::new();
        let look = Look {
            motion: true,
            ansi: true,
        };
        bloom(&mut out, look, &mut || true);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches(&format!("\x1b[{h}A")).count(), 1);
        assert!(text.contains(FRAMES[5].lines().next().unwrap()));
    }

    #[test]
    fn questions_default_to_the_first_choice_and_speak_french() {
        let mut answers = ["2", "", "9"].map(|s| Some(s.to_owned())).into_iter();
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
        assert!(said.iter().any(|s| s.contains("Thème")));
        // Closed input still finishes with defaults.
        let prefs = questions(&mut |_| {}, &mut |_| None, false);
        assert_eq!(prefs.language, "en");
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
