//! The last welcome question: which pixel pet lives in JARVIS's pill. Each is
//! drawn in the console, two pixels to a character, and the chosen one hops.

use design_tokens::pets::{self, Pet, SIZE};
use design_tokens::Rgb;
use settings::{BackendError, PerUserConfigBackend, SettingsBackend};
use std::path::Path;
use std::time::Duration;

use crate::welcome::{choice, Look};

/// Columns for one pet: its picture and a gap.
const CELL: usize = SIZE + 2;
const HOP: Duration = Duration::from_millis(180);

/// Shows every pet and returns the id picked, or `none`. Enter, or an answer
/// it cannot read, takes the first, the default.
pub fn question(
    say: &mut dyn FnMut(&str),
    ask: &mut dyn FnMut(&str) -> Option<String>,
    language: &str,
    look: Look,
) -> String {
    let french = language == "fr";
    let order: Vec<&Pet> = pets::all().iter().map(|pet| &**pet).collect();

    say(if french {
        "Qui vous accompagne ?\n"
    } else {
        "Who comes with you?\n"
    });
    // Without colour, and for screen readers, the names are enough.
    let per_row = if look.ansi {
        (look.size.0.saturating_sub(1) / CELL).clamp(1, 6)
    } else {
        1
    };
    for (row, pets) in order.chunks(per_row).enumerate() {
        if look.ansi {
            say(&format!("\n{}", picture(pets, false)));
        }
        for (i, pet) in pets.iter().enumerate() {
            // "Mochi the cat" is Mochi under its picture.
            let name = match look.ansi {
                true => first_name(pet),
                false => &pet.name,
            };
            let label = format!("{:>4}. {name}", row * per_row + i + 1);
            say(&match look.ansi {
                true => format!("{label:<CELL$}"),
                false => label,
            });
        }
        say("\n");
    }
    let nobody = order.len() + 1;
    let word = if french { "Personne" } else { "Nobody" };
    say(&format!("{nobody:>4}. {word}\n"));

    let picked = choice(ask("(Enter = 1)"), nobody);
    let Some(pet) = order.get(picked) else {
        say("\n");
        return pets::NONE.into();
    };
    if look.ansi {
        say(&format!("\n{}", picture(&[pet], false)));
        if look.motion {
            for moving in [true, false, true, false] {
                std::thread::sleep(HOP);
                say(&format!("\x1b[{}A{}", SIZE / 2, picture(&[pet], moving)));
            }
        }
    }
    say(&match french {
        true => format!("{} vous accompagne.\n\n", first_name(pet)),
        false => format!("{} is coming with you.\n\n", first_name(pet)),
    });
    pet.id.clone()
}

fn first_name(pet: &Pet) -> &str {
    pet.name.split(' ').next().unwrap_or(&pet.name)
}

/// Pets side by side, as `SIZE / 2` lines of half blocks.
fn picture(pets: &[&Pet], moving: bool) -> String {
    let mut out = String::new();
    let code = |c: Rgb| format!("{};{};{}", c.r, c.g, c.b);
    for y in (0..SIZE).step_by(2) {
        for pet in pets {
            for x in 0..SIZE {
                let (top, bottom) = (pet.pixel(moving, x, y), pet.pixel(moving, x, y + 1));
                out.push_str(&match (top, bottom) {
                    (None, None) => " ".into(),
                    (Some(c), None) => format!("\x1b[38;2;{}m▀\x1b[0m", code(c)),
                    (None, Some(c)) => format!("\x1b[38;2;{}m▄\x1b[0m", code(c)),
                    (Some(a), Some(b)) => {
                        format!("\x1b[38;2;{};48;2;{}m▀\x1b[0m", code(a), code(b))
                    }
                });
            }
            out.push_str(&" ".repeat(CELL - SIZE));
        }
        out.push('\n');
    }
    out
}

/// Tells Settings the companion or the startup picture. A choice made there
/// earlier stays.
pub fn keep(config: &Path, setting: &str, id: &str) -> Result<(), BackendError> {
    let mut settings = PerUserConfigBackend::new(config);
    if settings.read(setting)?.is_none() {
        settings.write(setting, &id.into(), false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::JARVIS_PILL_COMPANION;

    fn asked(answer: Option<&str>, look: Look) -> (String, String) {
        let mut text = String::new();
        let id = question(
            &mut |s| text.push_str(s),
            &mut |_| answer.map(str::to_owned),
            "en",
            look,
        );
        (id, text)
    }

    #[test]
    fn a_number_picks_enter_takes_the_first_and_the_last_is_nobody() {
        let plain = Look {
            motion: false,
            ansi: false,
            size: (0, 0),
        };
        let (id, text) = asked(Some(""), plain);
        assert_eq!(id, pets::DEFAULT);
        assert!(!text.contains('\x1b') && text.contains("2. Mochi the cat"));
        assert_eq!(asked(None, plain).0, pets::DEFAULT);
        assert_eq!(asked(Some("2"), plain).0, "cat");
        let last = (pets::all().len() + 1).to_string();
        assert_eq!(asked(Some(&last), plain).0, pets::NONE);
    }

    #[test]
    fn pictures_fit_the_console() {
        for columns in [40, 72, 120] {
            let look = Look {
                motion: false,
                ansi: true,
                size: (columns, 30),
            };
            let (_, text) = asked(None, look);
            for line in text.lines() {
                let mut wide = 0;
                let mut code = false;
                for letter in line.chars() {
                    match letter {
                        '\x1b' => code = true,
                        'm' if code => code = false,
                        _ if !code => wide += 1,
                        _ => {}
                    }
                }
                assert!(wide < columns, "{wide} of {columns}");
            }
        }
    }

    #[test]
    fn settings_gets_the_choice_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Settings").join("config.json");
        keep(&path, JARVIS_PILL_COMPANION, "frog").unwrap();
        keep(&path, JARVIS_PILL_COMPANION, "fox").unwrap();
        let mut settings = PerUserConfigBackend::new(&path);
        let kept = settings.read(JARVIS_PILL_COMPANION).unwrap();
        assert_eq!(kept, Some("frog".into()));
    }
}
