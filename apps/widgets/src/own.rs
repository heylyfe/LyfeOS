//! Widgets anyone can add: one small text file each. The rules for the file
//! are in `example.txt`, which is also what a new widget starts as.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

pub const EXAMPLE: &str = include_str!("example.txt");

/// 96-DPI pixels above the first line and below the last one.
pub const MARGIN: i32 = 16;
/// Letters on one line of normal and of small words.
const LETTERS: usize = 36;
const SMALL_LETTERS: usize = 44;
const MOST_ART: (usize, usize) = (120, 60);
/// No higher than this, so that it fits on a small screen.
const HIGHEST: i32 = 640;

/// One file, understood. The words can still have `{values}` in them.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    lines: Vec<Line>,
    pub open: Option<Open>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    Web(String),
    /// A LyfeOS app, by the name Setup knows.
    App(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Title(String),
    Big(String),
    Text(String),
    Small(String),
    Bar(String, u32),
    Art(Vec<String>),
}

impl Line {
    /// In 96-DPI pixels at normal size.
    pub fn height(&self) -> i32 {
        match self {
            Self::Title(_) => 32,
            Self::Big(_) => 72,
            Self::Text(_) => 24,
            Self::Small(_) => 20,
            Self::Bar(..) => 52,
            Self::Art(rows) => art_line(rows) * rows.len() as i32 + 8,
        }
    }
}

/// How high one row of a picture is; its letters are 3/5 as wide.
pub fn art_line(rows: &[String]) -> i32 {
    let widest = rows.iter().map(|row| row.chars().count()).max();
    (280 * 5 / 3 / widest.unwrap_or(1).max(1) as i32).clamp(3, 20)
}

pub fn height(lines: &[Line]) -> i32 {
    let all: i32 = lines.iter().map(Line::height).sum();
    all + 2 * MARGIN
}

/// What the `{values}` are made from.
#[derive(Clone, Copy)]
pub struct Now {
    pub time: NaiveDateTime,
    /// Percent of the processor, the memory and the Windows drive.
    pub pc: [u32; 3],
}

impl Own {
    /// Or what is wrong with it, in words for the person who wrote it.
    pub fn read(text: &str) -> Result<Self, String> {
        let text = text.trim_start_matches('\u{feff}');
        let mut own = Self {
            lines: Vec::new(),
            open: None,
        };
        let mut rows = text.lines().enumerate().peekable();
        while let Some((index, row)) = rows.next() {
            let wrong = |what: &str| format!("Line {}: {what}", index + 1);
            if row.trim().is_empty() || row.starts_with('#') {
                continue;
            }
            let Some((name, words)) = row.split_once(':') else {
                return Err(wrong("start it with text: or another name"));
            };
            let (name, words) = (name.trim().to_lowercase(), words.trim().to_owned());
            let line = match name.as_str() {
                "title" => Line::Title(words),
                "big" => Line::Big(words),
                "text" => Line::Text(words),
                "small" => Line::Small(words),
                "bar" => Line::Bar(words, 0),
                "art" => {
                    let is_art = |row: &str| row.trim().is_empty() || row.starts_with([' ', '\t']);
                    let mut art = Vec::new();
                    while let Some((_, row)) = rows.next_if(|(_, row)| is_art(row)) {
                        art.push(row.replace('\t', "    "));
                    }
                    Line::Art(tidy_art(art).map_err(|what| wrong(&what))?)
                }
                "open" => {
                    own.open = Some(open(&words).ok_or_else(|| {
                        wrong("open: takes https://... or the name of a LyfeOS app")
                    })?);
                    continue;
                }
                _ => return Err(wrong(&format!("{name}: is not a name I know"))),
            };
            // Any moment will do to find out whether it can be filled in.
            let any = Now {
                time: NaiveDate::default().into(),
                pc: [0; 3],
            };
            fill(&line, any).map_err(|what| wrong(&what))?;
            own.lines.push(line);
        }
        if own.lines.is_empty() {
            return Err("There is nothing in it yet".into());
        }
        Ok(own)
    }

    /// What it shows at one moment.
    pub fn lines(&self, now: Now) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut high = 2 * MARGIN;
        for line in &self.lines {
            for line in fill(line, now).unwrap_or_default() {
                high += line.height();
                if high > HIGHEST {
                    return lines;
                }
                lines.push(line);
            }
        }
        lines
    }

    pub fn measures_the_pc(&self) -> bool {
        self.lines.iter().any(|line| match line {
            Line::Title(words)
            | Line::Big(words)
            | Line::Text(words)
            | Line::Small(words)
            | Line::Bar(words, _) => {
                let words = words.to_lowercase();
                ["{processor}", "{memory}", "{disk}"]
                    .iter()
                    .any(|value| words.contains(value))
            }
            Line::Art(_) => false,
        })
    }
}

/// Only web pages and our own apps: a file from someone else must not be able
/// to start just any program.
fn open(words: &str) -> Option<Open> {
    if words.starts_with("https://") && !words.contains(char::is_whitespace) {
        return Some(Open::Web(words.into()));
    }
    let app = words.to_lowercase().replace(' ', "-");
    let is_name = !app.is_empty() && app.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    is_name.then_some(Open::App(app))
}

/// Without the empty rows around it and the space that all rows start with.
fn tidy_art(mut rows: Vec<String>) -> Result<Vec<String>, String> {
    let empty = |row: &String| row.trim().is_empty();
    while rows.last().is_some_and(empty) {
        rows.pop();
    }
    let before = rows.iter().take_while(|row| empty(row)).count();
    rows.drain(..before);
    let spaces = |row: &String| row.chars().take_while(|c| *c == ' ').count();
    let shared = rows.iter().filter(|row| !empty(row)).map(spaces).min();
    let rows: Vec<String> = rows
        .iter()
        .map(|row| {
            let row: String = row.chars().skip(shared.unwrap_or(0)).collect();
            row.trim_end().to_owned()
        })
        .collect();
    let widest = rows.iter().map(|row| row.chars().count()).max();
    match widest {
        None => Err("put the picture below art:, each line starting with a space".into()),
        Some(wide) if wide > MOST_ART.0 || rows.len() > MOST_ART.1 => Err(format!(
            "the picture is too large, {} letters by {} lines is the most",
            MOST_ART.0, MOST_ART.1
        )),
        Some(_) => Ok(rows),
    }
}

/// One line of the file, as the lines it takes on the widget.
fn fill(line: &Line, now: Now) -> Result<Vec<Line>, String> {
    Ok(match line {
        Line::Title(words) => vec![Line::Title(filled(words, now)?)],
        Line::Big(words) => vec![Line::Big(filled(words, now)?)],
        Line::Text(words) => wrapped(&filled(words, now)?, LETTERS, Line::Text),
        Line::Small(words) => wrapped(&filled(words, now)?, SMALL_LETTERS, Line::Small),
        Line::Bar(words, _) => {
            let words = filled(words, now)?;
            let (name, level) = words.rsplit_once(' ').unwrap_or(("", &words));
            let level = level.trim_end_matches('%').parse::<u32>();
            let level = level.map_err(|_| "end the bar with a number from 0 to 100")?;
            vec![Line::Bar(name.trim().into(), level.min(100))]
        }
        Line::Art(_) => vec![line.clone()],
    })
}

fn wrapped(words: &str, most: usize, line: fn(String) -> Line) -> Vec<Line> {
    let mut lines = vec![String::new()];
    for word in words.split_whitespace() {
        let last = lines.last_mut().expect("it starts with one");
        if last.is_empty() {
            last.push_str(word);
        } else if last.chars().count() + 1 + word.chars().count() <= most {
            last.push(' ');
            last.push_str(word);
        } else {
            lines.push(word.into());
        }
    }
    lines.into_iter().map(line).collect()
}

fn filled(words: &str, now: Now) -> Result<String, String> {
    let (mut done, mut rest) = (String::new(), words);
    while let Some((before, after)) = rest.split_once('{') {
        let (name, after) = after.split_once('}').ok_or("a { needs a }")?;
        done.push_str(before);
        done.push_str(&value(name, now).ok_or_else(|| format!("{{{name}}} is not one I know"))?);
        rest = after;
    }
    Ok(done + rest)
}

fn value(name: &str, now: Now) -> Option<String> {
    let name = name.trim().to_lowercase();
    let today = now.time.date();
    let share = |part: i64, whole: i64| (part * 100 / whole).to_string();
    let format = match name.as_str() {
        "time" => "%H:%M",
        "date" => "%-d %B",
        "weekday" => "%A",
        "month" => "%B",
        "year" => "%Y",
        "week" => "%-V",
        "processor" => return Some(now.pc[0].to_string()),
        "memory" => return Some(now.pc[1].to_string()),
        "disk" => return Some(now.pc[2].to_string()),
        "day done" => return Some(share(now.time.num_seconds_from_midnight().into(), 86_400)),
        "year done" => {
            let days = if today.leap_year() { 366 } else { 365 };
            return Some(share(today.ordinal0().into(), days));
        }
        _ => {
            let (day, sign) = match name.strip_prefix("days until ") {
                Some(day) => (day, 1),
                None => (name.strip_prefix("days since ")?, -1),
            };
            let day = date(day.trim(), today, sign)?;
            // A day that is over stays at 0.
            let days = (day - today).num_days() * i64::from(sign);
            return Some(days.max(0).to_string());
        }
    };
    Some(now.time.format(format).to_string())
}

/// "25 December 2026", "2026-12-25", or without a year: the next one, or with
/// `sign` -1 the last one.
fn date(words: &str, today: NaiveDate, sign: i32) -> Option<NaiveDate> {
    let whole = ["%d %B %Y", "%Y-%m-%d"];
    let read = |words: &str| {
        let mut formats = whole.iter();
        formats.find_map(|format| NaiveDate::parse_from_str(words, format).ok())
    };
    // Up to eight years on, for 29 February.
    read(words).or_else(|| {
        let years = (0..=8).map(|away| today.year() + away * sign);
        years
            .filter_map(|year| read(&format!("{words} {year}")))
            .find(|day| (*day - today).num_days() * i64::from(sign) >= 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        Now {
            time: day.and_hms_opt(12, 0, 0).unwrap(),
            pc: [24, 58, 41],
        }
    }

    fn one(text: &str) -> Line {
        Own::read(text).unwrap().lines(now()).remove(0)
    }

    #[test]
    fn the_example_works_as_it_is() {
        let lines = Own::read(EXAMPLE).unwrap().lines(now());
        let expected = [
            Line::Title("Christmas".into()),
            Line::Big("2".into()),
            Line::Text("days to go".into()),
            Line::Bar("This year".into(), 97),
        ];
        assert_eq!(lines, expected);
        // Every value it tells about exists.
        for part in EXAMPLE.split('{').skip(1) {
            let name = part.split_once('}').unwrap().0;
            assert!(value(name, now()).is_some(), "{name}");
        }
    }

    #[test]
    fn days_count_to_the_next_one_and_from_the_last_one() {
        let days = |words| value(words, now()).unwrap();
        assert_eq!(days("days until 23 December"), "0");
        assert_eq!(days("days until 1 January"), "9");
        assert_eq!(days("Days Until 25 dec 2027"), "367");
        assert_eq!(days("days until 2026-12-01"), "0");
        assert_eq!(days("days since 25 December"), "363");
        assert_eq!(days("days until 29 February"), "433");
        assert_eq!(value("days until 31 June", now()), None);
    }

    #[test]
    fn a_mistake_says_where_it_is() {
        let wrong = |text| Own::read(text).unwrap_err();
        assert_eq!(
            wrong("text: hi\nhello"),
            "Line 2: start it with text: or another name"
        );
        assert_eq!(wrong("text: {moon}"), "Line 1: {moon} is not one I know");
        assert_eq!(wrong("text: {time"), "Line 1: a { needs a }");
        assert!(wrong("bar: water lots").starts_with("Line 1: end the bar"));
        assert!(wrong("art:\ntext: hi").starts_with("Line 1: put the picture"));
        assert_eq!(wrong("# only this"), "There is nothing in it yet");
    }

    #[test]
    fn a_click_opens_web_pages_and_our_apps_only() {
        let opens = |words: &str| Own::read(&format!("open: {words}\ntext: x")).ok()?.open;
        let web = "https://example.com/a?b=c";
        assert_eq!(opens(web), Some(Open::Web(web.into())));
        assert_eq!(
            opens("Control Centre"),
            Some(Open::App("control-centre".into()))
        );
        for bad in [
            "calc.exe",
            r"C:\a.exe",
            "http://a",
            "file:///c:/a",
            "../x",
            "",
        ] {
            assert_eq!(opens(bad), None, "{bad}");
        }
    }

    #[test]
    fn pictures_keep_their_shape_and_long_words_go_on() {
        let art = one("\u{feff}art:\n\n   /\\\n\n  /  \\\n\ntext: hill");
        let rows = [" /\\", "", "/  \\"].map(str::to_owned);
        assert_eq!(art, Line::Art(rows.to_vec()));
        let long = Own::read(&format!("text: {}", "word ".repeat(20))).unwrap();
        assert_eq!(long.lines(now()).len(), 3);
        // Whatever is in the file, it stays on the screen.
        let huge = Own::read(&"big: 1\n".repeat(500)).unwrap().lines(now());
        assert!(height(&huge) <= HIGHEST);
        assert!(Own::read("bar: Memory {Memory}").unwrap().measures_the_pc());
    }
}
