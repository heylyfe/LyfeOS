//! Questions with one right answer, so they need no language model.

use chrono::{DateTime, Datelike, Timelike, Weekday};
use chrono_tz::{Tz, TZ_VARIANTS};
use daily_core::calculator::{evaluate_text, short_answer, Mode};
use daily_core::sheet::convert_line;
use desktop_agent::instant::spoken;
use lyfe_voice::contract::Language::{self, English, French};

const HELP_EN: &str = "Hold the talk key and ask me anything. I can open apps and websites, \
control windows, tabs, volume and music, type for you, search the web, open Windows settings, \
do sums, and tell the time.";
const HELP_FR: &str = "Maintenez la touche et demandez-moi ce que vous voulez. J'ouvre des \
applications et des sites, je gère les fenêtres, les onglets, le volume et la musique, j'écris \
pour vous, je cherche sur le web, j'ouvre les paramètres, je calcule et je donne l'heure.";

/// `chance` is any number; it only picks the side of a coin or a die.
pub(crate) fn answer(text: &str, now: DateTime<Tz>, chance: u64) -> Option<(String, Language)> {
    let said = spoken(text)
        .replace("what's", "what is")
        .replace("it's", "it is");
    let said = said.strip_prefix("jarvis ").unwrap_or(&said);
    let said = said.strip_suffix(" jarvis").unwrap_or(said);
    let said = said.trim_matches([' ', ',']);
    let english = |text: String| Some((text, English));
    let french = |text: String| Some((text, French));
    match said {
        "what time is it"
        | "what is the time"
        | "what time is it now"
        | "tell me the time"
        | "time" => return english(format!("It's {}.", clock_en(now))),
        "quelle heure est-il"
        | "quelle heure est il"
        | "il est quelle heure"
        | "l'heure"
        | "donne-moi l'heure" => return french(format!("Il est {}.", clock_fr(now))),
        "what day is it"
        | "what day is it today"
        | "what is the date"
        | "what is today's date"
        | "what is the date today"
        | "what is today"
        | "date" => return english(format!("It's {}.", date_en(now))),
        "quel jour on est"
        | "on est quel jour"
        | "quel jour sommes-nous"
        | "quelle est la date"
        | "quelle est la date d'aujourd'hui"
        | "on est le combien" => return french(format!("Nous sommes {}.", date_fr(now))),
        "flip a coin" | "toss a coin" | "heads or tails" => {
            return english(["Heads.", "Tails."][(chance % 2) as usize].into())
        }
        "pile ou face" | "lance une pièce" => {
            return french(["Pile.", "Face."][(chance % 2) as usize].into())
        }
        "roll a die" | "roll a dice" | "roll the dice" => {
            return english(format!("{}.", chance % 6 + 1))
        }
        "lance un dé" | "lance le dé" => return french(format!("{}.", chance % 6 + 1)),
        "hello" | "hi" | "hey" | "good morning" | "good evening" | "good afternoon" => {
            return english(format!("{}. What can I do?", greeting_en(now)))
        }
        "bonjour" | "salut" | "bonsoir" => {
            let hello = if now.hour() < 18 {
                "Bonjour"
            } else {
                "Bonsoir"
            };
            return french(format!("{hello}. Que puis-je faire ?"));
        }
        "thank you" | "thanks" => return english("You're welcome.".into()),
        "merci" => return french("Je vous en prie.".into()),
        "what can you do" | "what can i say" | "help" => return english(HELP_EN.into()),
        "que peux-tu faire" | "que sais-tu faire" | "qu'est-ce que tu peux faire" | "aide" => {
            return french(HELP_FR.into())
        }
        _ => {}
    }
    for start in ["what time is it in ", "what is the time in ", "time in "] {
        if let Some(there) = said.strip_prefix(start).and_then(place) {
            let there = now.with_timezone(&there);
            return english(format!("It's {} there.", clock_en(there)));
        }
    }
    for start in ["quelle heure est-il à ", "quelle heure est-il au "] {
        if let Some(there) = said.strip_prefix(start).and_then(place) {
            let there = now.with_timezone(&there);
            return french(format!("Là-bas, il est {}.", clock_fr(there)));
        }
    }
    for (starts, language) in [
        (
            &["what is ", "how much is ", "calculate ", "convert ", ""][..],
            English,
        ),
        (
            &[
                "combien font ",
                "combien fait ",
                "calcule ",
                "convertis ",
                "",
            ][..],
            French,
        ),
    ] {
        let sum = starts.iter().find_map(|start| said.strip_prefix(start))?;
        if let Some(result) = work_out(sum, language) {
            return Some((result, language));
        }
    }
    None
}

fn clock_en(at: DateTime<Tz>) -> String {
    let (pm, hour) = at.hour12();
    let half = if pm { "PM" } else { "AM" };
    match at.minute() {
        0 => format!("{hour} {half}"),
        minute => format!("{hour}:{minute:02} {half}"),
    }
}

fn clock_fr(at: DateTime<Tz>) -> String {
    let hours = if at.hour() < 2 { "heure" } else { "heures" };
    match at.minute() {
        0 => format!("{} {hours}", at.hour()),
        minute => format!("{} {hours} {minute}", at.hour()),
    }
}

fn greeting_en(at: DateTime<Tz>) -> &'static str {
    match at.hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn date_en(at: DateTime<Tz>) -> String {
    at.format("%A, %B %-d").to_string()
}

fn date_fr(at: DateTime<Tz>) -> String {
    let day = match at.weekday() {
        Weekday::Mon => "lundi",
        Weekday::Tue => "mardi",
        Weekday::Wed => "mercredi",
        Weekday::Thu => "jeudi",
        Weekday::Fri => "vendredi",
        Weekday::Sat => "samedi",
        Weekday::Sun => "dimanche",
    };
    const MONTHS: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    let number = match at.day() {
        1 => "1er".to_string(),
        number => number.to_string(),
    };
    format!("{day} {number} {}", MONTHS[at.month0() as usize])
}

/// shortcut: only cities that have a time zone of their own, by their English
/// name; a list of cities is the next step.
fn place(name: &str) -> Option<Tz> {
    let name = match name {
        "new york city" | "nyc" => "new_york".to_string(),
        "londres" => "london".to_string(),
        name => name.replace(' ', "_"),
    };
    TZ_VARIANTS.iter().copied().find(|zone| {
        zone.name()
            .rsplit_once('/')
            .is_some_and(|(_, city)| city.eq_ignore_ascii_case(&name))
    })
}

/// "twelve times 8" or "5 km in miles". None when it is anything else.
fn work_out(said: &str, language: Language) -> Option<String> {
    let mut sum = format!(" {} ", digits(said, language));
    if let Some(answer) = converted(&sum) {
        return Some(format!("{}.", decimals(&answer, language)));
    }
    for (words, sign) in [
        (" percent of ", " /100* "),
        ("% of ", " /100* "),
        (" pour cent de ", " /100* "),
        ("% de ", " /100* "),
        (" multiplied by ", " * "),
        (" divided by ", " / "),
        (" divisé par ", " / "),
        (" times ", " * "),
        (" fois ", " * "),
        (" x ", " * "),
        (" over ", " / "),
        (" plus ", " + "),
        (" minus ", " - "),
        (" moins ", " - "),
        (" squared ", " ^2 "),
        (" au carré ", " ^2 "),
    ] {
        sum = sum.replace(words, sign);
    }
    let allowed = |c: char| c.is_ascii_digit() || " +-*/^().".contains(c);
    let sum = sum.trim();
    if !sum.chars().all(allowed) || !sum.contains(['+', '-', '*', '/', '^']) {
        return None;
    }
    let mode = if sum.contains('^') {
        Mode::ScientificDegrees
    } else {
        Mode::Standard
    };
    let answer = short_answer(&evaluate_text(sum, mode).ok()?);
    Some(format!("{}.", decimals(&answer, language)))
}

/// "10 km in miles". The converter only knows the names of one unit.
fn converted(said: &str) -> Option<String> {
    let line: Vec<&str> = said
        .split_whitespace()
        .filter(|word| !["degrees", "degree", "degrés"].contains(word))
        .map(|word| match word {
            "celsius" => word,
            "inches" => "inch",
            word => word
                .strip_suffix('s')
                .filter(|unit| unit.len() > 2)
                .unwrap_or(word),
        })
        .collect();
    let answer = convert_line(&line.join(" "))?;
    let number: f64 = answer.split_whitespace().next()?.parse().ok()?;
    // Two decimals are enough to hear; a tiny answer keeps them all.
    let number = match (number * 100.0).round() / 100.0 {
        0.0 => number,
        short => short,
    };
    Some(format!("{number} {}", said.split_whitespace().last()?))
}

fn decimals(answer: &str, language: Language) -> String {
    match language {
        French => answer.replace('.', ","),
        _ => answer.to_string(),
    }
}

/// Numbers in words as digits: "twenty five", "quatre-vingt-dix".
fn digits(said: &str, language: Language) -> String {
    let words: &[(&str, u64)] = match language {
        French => &[
            ("zéro", 0),
            ("un", 1),
            ("une", 1),
            ("deux", 2),
            ("trois", 3),
            ("quatre", 4),
            ("cinq", 5),
            ("six", 6),
            ("sept", 7),
            ("huit", 8),
            ("neuf", 9),
            ("dix", 10),
            ("onze", 11),
            ("douze", 12),
            ("treize", 13),
            ("quatorze", 14),
            ("quinze", 15),
            ("seize", 16),
            ("vingt", 20),
            ("vingts", 20),
            ("trente", 30),
            ("quarante", 40),
            ("cinquante", 50),
            ("soixante", 60),
            ("cent", 100),
            ("cents", 100),
            ("mille", 1000),
        ],
        _ => &[
            ("zero", 0),
            ("a", 1),
            ("one", 1),
            ("two", 2),
            ("three", 3),
            ("four", 4),
            ("five", 5),
            ("six", 6),
            ("seven", 7),
            ("eight", 8),
            ("nine", 9),
            ("ten", 10),
            ("eleven", 11),
            ("twelve", 12),
            ("thirteen", 13),
            ("fourteen", 14),
            ("fifteen", 15),
            ("sixteen", 16),
            ("seventeen", 17),
            ("eighteen", 18),
            ("nineteen", 19),
            ("twenty", 20),
            ("thirty", 30),
            ("forty", 40),
            ("fifty", 50),
            ("sixty", 60),
            ("seventy", 70),
            ("eighty", 80),
            ("ninety", 90),
            ("hundred", 100),
            ("thousand", 1000),
        ],
    };
    let value = |word: &str| {
        words
            .iter()
            .find(|(name, _)| *name == word)
            .map(|(_, value)| *value)
    };
    // Only between words, so "5-3" stays a sum.
    let mut text = String::new();
    let chars: Vec<char> = said.chars().collect();
    for (at, c) in chars.iter().enumerate() {
        let joins = *c == '-'
            && at > 0
            && chars[at - 1].is_alphabetic()
            && chars.get(at + 1).is_some_and(|next| next.is_alphabetic());
        text.push(if joins { ' ' } else { *c });
    }
    let said: Vec<&str> = text.split_whitespace().collect();
    let mut out = Vec::new();
    // What came before "thousand", and what came after it.
    let mut open: Option<(u64, u64)> = None;
    for (at, word) in said.iter().enumerate() {
        let next = said.get(at + 1).and_then(|word| value(word));
        let percent = *word == "cent" && at > 0 && said[at - 1] == "pour";
        open = match (open, value(word).filter(|_| !percent)) {
            (None, Some(1)) if *word == "a" && !matches!(next, Some(100 | 1000)) => {
                out.push(word.to_string());
                None
            }
            (None, Some(number)) => Some((0, number)),
            (Some((big, small)), Some(1000)) => Some((big + small.max(1) * 1000, 0)),
            (Some((big, small)), Some(100)) => Some((big, small.max(1) * 100)),
            (Some((big, small)), Some(20)) if small % 100 == 4 => Some((big, small + 76)),
            (Some((big, small)), Some(number)) => Some((big, small + number)),
            (Some(number), None) if matches!(*word, "and" | "et") && next.is_some() => Some(number),
            (number, None) => {
                out.extend(number.map(|(big, small)| (big + small).to_string()));
                out.push(word.to_string());
                None
            }
        };
    }
    out.extend(open.map(|(big, small)| (big + small).to_string()));
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ask(text: &str) -> Option<String> {
        let now = chrono_tz::Europe::Paris
            .with_ymd_and_hms(2026, 12, 23, 9, 5, 0)
            .unwrap();
        answer(text, now, 3).map(|(text, _)| text)
    }

    #[test]
    fn the_time_and_date_are_right_here_and_elsewhere() {
        for (question, said) in [
            ("What time is it?", "It's 9:05 AM."),
            ("Quelle heure est-il ?", "Il est 9 heures 5."),
            ("What's the date today?", "It's Wednesday, December 23."),
            ("Quel jour on est ?", "Nous sommes mercredi 23 décembre."),
            ("What time is it in Tokyo?", "It's 5:05 PM there."),
            ("What time is it in New York?", "It's 3:05 AM there."),
            ("Hello, Jarvis.", "Good morning. What can I do?"),
            ("Good morning.", "Good morning. What can I do?"),
            ("Roll a die", "4."),
        ] {
            assert_eq!(ask(question).unwrap_or_default(), said, "{question}");
        }
    }

    #[test]
    fn sums_work_in_words_and_digits() {
        for (question, said) in [
            ("What is 12 times 8?", "96."),
            ("what's twenty five plus one hundred and seven", "132."),
            ("What is 15 percent of 80?", "12."),
            ("How much is two thousand and ten minus 11?", "1999."),
            ("7 squared", "49."),
            ("Combien font quatre-vingt-dix-sept fois deux ?", "194."),
            ("combien fait deux cent vingt et un plus mille", "1221."),
            ("Combien font vingt pour cent de cinquante", "10."),
            ("combien font 1 divisé par 4", "0,25."),
            ("what is 10 km in miles", "6.21 miles."),
            (
                "convert twenty degrees celsius to fahrenheit",
                "68 fahrenheit.",
            ),
        ] {
            assert_eq!(ask(question).as_deref(), Some(said), "{question}");
        }
    }

    #[test]
    fn everything_else_goes_to_the_model() {
        for question in [
            "What is a black hole?",
            "What is the time zone of Mars?",
            "One day I will go",
            "what is love",
            "12",
            "What time is it in Narnia?",
            "what is 5 divided by 0",
        ] {
            assert_eq!(ask(question), None, "{question}");
        }
    }
}
