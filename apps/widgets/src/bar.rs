//! The bar: which islands it has, what each one says and where it stands. No
//! window and no drawing in here.

use crate::own::Line;
use crate::{Appointment, CalendarFace, Kind, WeatherFace};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use weather_core::Sky;

/// One round piece of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub enum Island {
    /// Launcher, the apps you keep there and the open ones. Always there.
    Apps,
    Weather,
    Event,
    Processor,
    Memory,
    Disk,
    Clock,
    /// Control Centre, and the icons that Windows keeps beside its clock.
    Controls,
    Pet,
    /// From a file, by the file's name without `.txt`.
    Own(&'static str),
}

const OWN: &str = "own:";

impl Island {
    /// In the order they stand in at first.
    pub const BUILT_IN: [Self; 9] = [
        Self::Weather,
        Self::Processor,
        Self::Memory,
        Self::Disk,
        Self::Apps,
        Self::Event,
        Self::Clock,
        Self::Controls,
        Self::Pet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Apps => "Apps",
            Self::Weather => "Weather",
            Self::Event => "Next event",
            Self::Processor => "Processor",
            Self::Memory => "Memory",
            Self::Disk => "Disk",
            Self::Clock => "Clock",
            Self::Controls => "Controls",
            Self::Pet => "Pet",
            Self::Own(name) => name,
        }
    }

    pub fn of(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Own(name) => Some(Self::Own(name)),
            _ => None,
        }
    }

    fn is_on_at_first(self) -> bool {
        !matches!(self, Self::Event | Self::Disk | Self::Pet | Self::Own(_))
    }
}

impl From<Island> for String {
    fn from(island: Island) -> Self {
        match island {
            Island::Own(name) => format!("{OWN}{name}"),
            built_in => built_in.name().to_lowercase(),
        }
    }
}

impl<'de> Deserialize<'de> for Island {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let own = text.strip_prefix(OWN).map(Kind::own).and_then(Self::of);
        let mut built_in = Self::BUILT_IN.into_iter();
        built_in
            .find(|island| String::from(*island) == text)
            .or(own)
            .ok_or_else(|| serde::de::Error::custom("no such island"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub island: Island,
    pub on: bool,
}

/// What is remembered of the bar.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bar {
    pub on: bool,
    /// Whether the taskbar of Windows hides while the bar is there.
    pub alone: bool,
    /// From left to right.
    pub places: Vec<Place>,
    /// The apps that stay on the bar when they are closed.
    pub kept: Vec<App>,
}

impl Bar {
    /// Whatever the file says, each built-in island is there once.
    pub fn read(text: &str) -> Self {
        let saved: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let list = |name: &str| saved[name].as_array().cloned().unwrap_or_default();
        let is = |name: &str| saved[name].as_bool() == Some(true);
        let mut places: Vec<Place> = Vec::new();
        for place in list("places") {
            let Ok(place) = serde_json::from_value::<Place>(place) else {
                continue;
            };
            if !places.iter().any(|known| known.island == place.island) {
                places.push(place);
            }
        }
        for island in Island::BUILT_IN {
            if !places.iter().any(|known| known.island == island) {
                let on = island.is_on_at_first();
                places.push(Place { island, on });
            }
        }
        for place in &mut places {
            place.on |= place.island == Island::Apps;
        }
        let kept = list("kept").into_iter();
        Self {
            on: is("on"),
            alone: is("alone"),
            places,
            kept: kept
                .filter_map(|app| serde_json::from_value(app).ok())
                .collect(),
        }
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).expect("the bar is plain JSON")
    }

    pub fn has(&self, island: Island) -> bool {
        let mut places = self.places.iter();
        places.any(|place| place.island == island && place.on)
    }

    pub fn turn(&mut self, island: Island, on: bool) {
        let known = self.places.iter_mut().find(|place| place.island == island);
        match known {
            Some(place) => place.on = on,
            None => self.places.push(Place { island, on }),
        }
    }

    /// Puts `island` where `other` is; `other` and those between make room.
    pub fn move_to(&mut self, island: Island, other: Island) {
        let find = |island| self.places.iter().position(|place| place.island == island);
        if let (Some(from), Some(to)) = (find(island), find(other)) {
            let place = self.places.remove(from);
            self.places.insert(to, place);
        }
    }
}

/// An app, by what stays the same when it is updated.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    /// One of LyfeOS, by the name Setup knows.
    Ours(String),
    /// One from the Store, by the id Windows starts it with.
    Store(String),
    /// Any other, by its program file.
    File(String),
}

impl App {
    /// `root` is where Setup puts our apps. `None` when Windows does not tell
    /// whose window it is.
    pub fn of(exe: &str, store_id: Option<&str>, class: &str, root: &str) -> Option<Self> {
        if let Some(id) = store_id {
            return Some(Self::Store(id.into()));
        }
        let inside = |root: &str| {
            let start = exe.get(..root.len())?;
            let rest = exe.get(root.len()..)?.strip_prefix('\\')?;
            start.eq_ignore_ascii_case(root).then_some(rest)
        };
        if let Some(rest) = inside(root) {
            let id = rest.split('\\').next()?.to_lowercase();
            return Some(Self::Ours(id));
        }
        let name = exe.rsplit('\\').next()?;
        if class.starts_with("LyfeOS") {
            let id = name.to_lowercase().trim_end_matches(".exe").to_owned();
            return Some(Self::Ours(id));
        }
        (!name.is_empty()).then(|| Self::File(exe.into()))
    }

    pub fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(one), Self::File(two)) => one.eq_ignore_ascii_case(two),
            _ => self == other,
        }
    }

    /// Until a window says it better.
    pub fn name(&self) -> String {
        let id = match self {
            Self::Ours(id) => id,
            Self::Store(id) => {
                let id = id.split(['_', '!']).next().unwrap_or(id);
                id.rsplit('.').next().unwrap_or(id)
            }
            Self::File(exe) => {
                let name = exe.rsplit('\\').next().unwrap_or(exe);
                name.strip_suffix(".exe").unwrap_or(name)
            }
        };
        let mut letters = id.chars();
        let first = letters.next().map(|letter| letter.to_uppercase());
        let name: String = first.into_iter().flatten().chain(letters).collect();
        name.replace('-', " ")
    }
}

/// One open window.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    /// Its number in Windows.
    pub window: isize,
    pub app: App,
    pub title: String,
}

/// One icon on the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub app: App,
    pub windows: Vec<(isize, String)>,
    /// One of its windows is in front.
    pub in_front: bool,
    /// It asked to be looked at.
    pub calls: bool,
}

/// The kept apps first, then the others in the order they came. `before` is
/// what the bar shows now, so that no icon jumps when another window comes to
/// the front.
pub fn buttons(
    before: &[Button],
    kept: &[App],
    open: &[Open],
    front: isize,
    calling: &[isize],
) -> Vec<Button> {
    let mut order: Vec<&App> = Vec::new();
    let known = before.iter().map(|button| &button.app);
    for app in kept
        .iter()
        .chain(known)
        .chain(open.iter().map(|one| &one.app))
    {
        if !order.iter().any(|other| other.is(app)) {
            order.push(app);
        }
    }
    let button = |app: &App| {
        let mut windows: Vec<(isize, String)> = open
            .iter()
            .filter(|one| one.app.is(app))
            .map(|one| (one.window, one.title.clone()))
            .collect();
        windows.sort_by_key(|(window, _)| *window);
        let has = |window: &isize| windows.iter().any(|(own, _)| own == window);
        Button {
            app: app.clone(),
            in_front: has(&front),
            calls: calling.iter().any(has),
            windows,
        }
    };
    let is_kept = |app: &App| kept.iter().any(|other| other.is(app));
    let buttons = order.into_iter().map(button);
    buttons
        .filter(|button| !button.windows.is_empty() || is_kept(&button.app))
        .collect()
}

/// What a click on an icon does.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Start,
    Show(isize),
    Minimise(isize),
    /// Several windows: ask which.
    Choose,
}

impl Button {
    pub fn click(&self) -> Click {
        match self.windows[..] {
            [] => Click::Start,
            [(window, _)] if self.in_front => Click::Minimise(window),
            [(window, _)] => Click::Show(window),
            _ => Click::Choose,
        }
    }
}

/// Which small picture stands before a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    Processor,
    Memory,
    Disk,
    /// A bar of a widget from a file.
    Own,
}

/// What an island shows. It is only drawn again when this changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Apps {
        buttons: Vec<Button>,
        /// How many more there are than fit.
        more: usize,
    },
    Weather {
        sky: Sky,
        night: bool,
        temperature: String,
    },
    /// When and what.
    Event(String, String),
    Jar {
        level: u32,
        gauge: Gauge,
        value: String,
        label: String,
    },
    Clock {
        date: String,
        time: String,
    },
    Controls,
    /// Its id, and which of its two pictures.
    Pet(String, bool),
    /// Something strong and something quiet.
    Words(String, String),
}

impl Content {
    pub fn clock(now: NaiveDateTime) -> Self {
        Self::Clock {
            date: now.format("%a %-d %b").to_string(),
            time: now.format("%H:%M").to_string(),
        }
    }

    pub fn weather(face: &WeatherFace) -> Self {
        let words = |what: &str| Self::Words(what.into(), String::new());
        match face {
            WeatherFace::Known {
                sky,
                night,
                temperature,
                ..
            } => Self::Weather {
                sky: *sky,
                night: *night,
                temperature: temperature.clone(),
            },
            WeatherFace::NoCity => words("Pick a city"),
            WeatherFace::Asking => words("…"),
            WeatherFace::Failed(_) => words("No forecast"),
        }
    }

    pub fn event(now: NaiveDateTime, events: Option<&[Appointment]>) -> Self {
        let next = CalendarFace::new(now, events).next;
        match next.map(|next| next.into_iter().next()) {
            Some(Some((when, what))) => Self::Event(when, short(&what)),
            Some(None) => Self::Words(String::new(), "Nothing planned".into()),
            None => Self::Words(String::new(), "Events could not be read".into()),
        }
    }

    pub fn part(island: Island, level: u32) -> Self {
        let (gauge, label) = match island {
            Island::Processor => (Gauge::Processor, "CPU"),
            Island::Memory => (Gauge::Memory, "RAM"),
            _ => (Gauge::Disk, "disk"),
        };
        Self::Jar {
            level,
            gauge,
            value: format!("{level}%"),
            label: label.into(),
        }
    }

    /// The most important part of a widget from a file: its first bar, or its
    /// big words with the line after them.
    pub fn own(lines: &Result<Vec<Line>, String>) -> Self {
        let Ok(lines) = lines else {
            return Self::Words(String::new(), "Its file has a mistake".into());
        };
        let bar = lines.iter().find_map(|line| match line {
            Line::Bar(name, level) => Some((name, *level)),
            _ => None,
        });
        let mut words = lines.iter().filter_map(|line| match line {
            Line::Title(words) | Line::Text(words) | Line::Small(words) => Some(words),
            _ => None,
        });
        let big = lines.iter().enumerate().find_map(|(at, line)| match line {
            Line::Big(words) => Some((at, words)),
            _ => None,
        });
        match (big, bar) {
            (Some((at, big)), _) => {
                let after = lines[at + 1..].iter().find_map(|line| match line {
                    Line::Text(words) | Line::Small(words) => Some(words),
                    _ => None,
                });
                let beside = after.or_else(|| words.next()).map_or("", String::as_str);
                Self::Words(short(big), short(beside))
            }
            (None, Some((name, level))) => Self::Jar {
                level,
                gauge: Gauge::Own,
                value: format!("{level}%"),
                label: short(name),
            },
            (None, None) => {
                let first = words.next().map_or("", String::as_str);
                let has_title = matches!(lines.first(), Some(Line::Title(_)));
                let next = words.next().filter(|_| has_title);
                Self::Words(short(first), short(next.map_or("", String::as_str)))
            }
        }
    }

    /// What a screen reader says.
    pub fn spoken(&self, island: Island) -> String {
        let name = island.name();
        match self {
            Self::Apps { buttons, .. } => {
                let names: Vec<String> = buttons.iter().map(|one| one.app.name()).collect();
                format!("{name}: {}", names.join(", "))
            }
            Self::Weather { temperature, .. } => format!("{name} {temperature}"),
            Self::Event(when, what) => format!("{name}: {when} {what}"),
            Self::Jar { value, .. } => format!("{name} {value}"),
            Self::Clock { date, time } => format!("{time}, {date}"),
            Self::Controls | Self::Pet(..) => name.into(),
            Self::Words(strong, quiet) => {
                format!("{name}: {}", format!("{strong} {quiet}").trim())
            }
        }
    }
}

/// An island is no place for a whole sentence.
fn short(words: &str) -> String {
    const MOST: usize = 26;
    if words.chars().count() <= MOST {
        return words.into();
    }
    let start: String = words.chars().take(MOST - 1).collect();
    format!("{}…", start.trim_end())
}

/// Where each island starts, for a row in the middle of `room` pixels.
pub fn row(widths: &[i32], gap: i32, room: i32) -> Vec<i32> {
    let gaps = gap * (widths.len() as i32 - 1).max(0);
    let mut left = (room - widths.iter().sum::<i32>() - gaps) / 2;
    let place = |width: &i32| {
        let at = left;
        left += width + gap;
        at
    };
    widths.iter().map(place).collect()
}

/// The island whose place a dragged one takes: the one its middle is over.
pub fn over(middle: i32, lefts: &[i32], widths: &[i32]) -> Option<usize> {
    let mut spans = lefts.iter().zip(widths);
    spans.position(|(left, width)| (*left..left + width).contains(&middle))
}

/// A value that follows its goal like something on a spring, and turns around
/// smoothly when the goal changes on the way.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub at: f32,
    pub goal: f32,
    speed: f32,
}

impl Spring {
    /// Higher is faster. This one arrives in about a quarter of a second.
    const PULL: f32 = 22.0;

    pub fn new(at: f32) -> Self {
        Self {
            at,
            goal: at,
            speed: 0.0,
        }
    }

    pub fn put(&mut self, at: f32) {
        *self = Self::new(at);
    }

    /// The exact way of a spring that comes to rest without swinging, so a
    /// late step does no harm.
    pub fn step(&mut self, seconds: f32) {
        let away = self.at - self.goal;
        let push = self.speed + Self::PULL * away;
        let fade = (-Self::PULL * seconds).exp();
        self.at = self.goal + (away + push * seconds) * fade;
        self.speed = (push - Self::PULL * (away + push * seconds)) * fade;
    }

    /// Whether it is there, for a value where `near` is too little to see.
    pub fn rests(&self, near: f32) -> bool {
        (self.at - self.goal).abs() < near && self.speed.abs() < near * Self::PULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn file(name: &str) -> App {
        App::File(format!(r"C:\Apps\{name}.exe"))
    }

    fn open(window: isize, app: &App) -> Open {
        Open {
            window,
            app: app.clone(),
            title: format!("Window {window}"),
        }
    }

    #[test]
    fn a_strange_file_still_gives_a_whole_bar() {
        for text in [
            "",
            "[]",
            r#"{"places": 3, "on": "yes"}"#,
            r#"{"places":[{"x":1}]}"#,
        ] {
            let bar = Bar::read(text);
            assert!(!bar.on && !bar.alone);
            assert_eq!(bar.places.len(), Island::BUILT_IN.len());
            assert!(bar.has(Island::Clock) && !bar.has(Island::Pet));
            assert!(bar.kept.is_empty());
        }
        let mut bar = Bar::read("");
        (bar.on, bar.alone) = (true, true);
        bar.kept = vec![file("Paint"), App::Store("Some.App_1!x".into())];
        let own = Island::of(Kind::own("My tea")).unwrap();
        bar.turn(own, true);
        bar.turn(Island::Clock, false);
        bar.move_to(own, Island::Weather);
        assert_eq!(bar.places[0].island, own);
        assert_eq!(Bar::read(&bar.write()), bar);
        // The apps can't be switched off by hand either.
        let bar = Bar::read(r#"{"places":[{"island":"apps","on":false}]}"#);
        assert!(bar.has(Island::Apps));
    }

    #[test]
    fn an_app_keeps_its_name_when_it_is_updated() {
        let root = r"C:\Users\a\AppData\Local\Programs\LyfeOS";
        let mail = format!(r"{}\mail\0.1.0\mail.exe", root.to_uppercase());
        let ours = App::Ours("mail".into());
        assert_eq!(App::of(&mail, None, "x", root), Some(ours.clone()));
        let built = App::of(r"D:\build\Mail.exe", None, "LyfeOS.Mail.Window", root);
        assert_eq!(built, Some(ours));
        let other = r"C:\Programs\LyfeOS\é.exe";
        assert_eq!(
            App::of(other, None, "x", root),
            Some(App::File(other.into()))
        );
        assert_eq!(App::of("", None, "x", root), None);
        assert_eq!(App::Ours("control-centre".into()).name(), "Control centre");
        assert_eq!(
            App::Store("Microsoft.Paint_8wek!App".into()).name(),
            "Paint"
        );
    }

    #[test]
    fn icons_stay_where_they_are() {
        let (paint, web, chat) = (file("Paint"), file("Web"), file("Chat"));
        let kept = [paint.clone()];
        let first = buttons(&[], &kept, &[open(9, &web), open(5, &chat)], 9, &[]);
        let names = |all: &[Button]| -> Vec<String> { all.iter().map(|b| b.app.name()).collect() };
        assert_eq!(names(&first), ["Paint", "Web", "Chat"]);
        assert_eq!(first[0].click(), Click::Start);
        assert_eq!(first[1].click(), Click::Minimise(9));
        assert_eq!(first[2].click(), Click::Show(5));
        // Windows lists the window in front first; the icons don't follow.
        let windows = [open(7, &chat), open(5, &chat), open(9, &web)];
        let second = buttons(&first, &kept, &windows, 7, &[9]);
        assert_eq!(names(&second), ["Paint", "Web", "Chat"]);
        assert_eq!(second[2].click(), Click::Choose);
        assert!(second[1].calls && !second[2].calls && second[2].in_front);
        // The one that closed goes, the kept one stays.
        assert_eq!(names(&buttons(&second, &kept, &[], 0, &[])), ["Paint"]);
    }

    #[test]
    fn the_row_stands_in_the_middle() {
        assert_eq!(row(&[100, 50], 10, 360), [100, 210]);
        assert_eq!(row(&[], 10, 360), Vec::<i32>::new());
        assert_eq!(over(215, &[100, 210], &[100, 50]), Some(1));
        assert_eq!(over(205, &[100, 210], &[100, 50]), None);
    }

    #[test]
    fn a_spring_arrives_and_never_goes_past() {
        let mut spring = Spring::new(0.0);
        spring.goal = 100.0;
        let mut last = 0.0;
        for _ in 0..60 {
            spring.step(0.01);
            assert!(spring.at >= last && spring.at <= 100.01);
            last = spring.at;
        }
        assert!(spring.rests(0.5));
        // However late the next step comes.
        spring.goal = 0.0;
        spring.step(30.0);
        assert!(spring.at.abs() < 0.01 && spring.rests(0.5));
    }

    #[test]
    fn a_widget_from_a_file_becomes_a_few_words() {
        let read = |text: &str| {
            let time = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
            let time = time.and_hms_opt(9, 5, 0).unwrap();
            let own = crate::own::Own::read(text).unwrap();
            Content::own(&Ok(own.lines(crate::own::Now { time, pc: [0; 3] })))
        };
        let words = |a: &str, b: &str| Content::Words(a.into(), b.into());
        let christmas = "title: Christmas\nbig: {days until 25 December}\ntext: days to go";
        assert_eq!(read(christmas), words("7", "days to go"));
        assert_eq!(read("title: Tea\nbig: 4"), words("4", "Tea"));
        assert_eq!(read("title: Tea\ntext: is ready"), words("Tea", "is ready"));
        let Content::Jar { level, label, .. } = read("bar: Thesis 40") else {
            panic!()
        };
        assert_eq!((level, label.as_str()), (40, "Thesis"));
        let long = read("text: a very long line that nobody would want on a bar");
        assert_eq!(long, words("a very long line that nob…", ""));
        assert!(matches!(
            Content::own(&Err("no".into())),
            Content::Words(..)
        ));
    }

    #[test]
    fn the_clock_and_the_next_event() {
        let now = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let now = now.and_hms_opt(9, 5, 0).unwrap();
        let Content::Clock { date, time } = Content::clock(now) else {
            panic!()
        };
        assert_eq!((date.as_str(), time.as_str()), ("Fri 25 Dec", "09:05"));
        let dinner = Appointment {
            start: now.date().and_hms_opt(19, 0, 0).unwrap(),
            end: now.date().and_hms_opt(22, 0, 0).unwrap(),
            all_day: false,
            title: "Dinner".into(),
        };
        let event = Content::event(now, Some(&[dinner]));
        assert_eq!(event, Content::Event("19:00".into(), "Dinner".into()));
        assert_eq!(event.spoken(Island::Event), "Next event: 19:00 Dinner");
        assert_ne!(Content::event(now, Some(&[])), Content::event(now, None));
    }
}
