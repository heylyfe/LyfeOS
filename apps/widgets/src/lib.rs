//! What each widget says, where it stands and what is remembered of it. No
//! window and no drawing in here.

pub mod bar;
pub mod own;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use daily_core::calendar::{day_bounds, Calendar, Occurrence};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use weather_core::{degrees, sky, Forecast, Place, Sky};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub enum Kind {
    Clock,
    Weather,
    Calendar,
    Pc,
    Cat,
    /// From a file, by the file's name without `.txt`.
    Own(&'static str),
}

/// How the saved file names a widget from a file.
const OWN: &str = "own:";

impl From<Kind> for String {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Clock => "clock".into(),
            Kind::Weather => "weather".into(),
            Kind::Calendar => "calendar".into(),
            Kind::Pc => "pc".into(),
            Kind::Cat => "cat".into(),
            Kind::Own(name) => format!("{OWN}{name}"),
        }
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let mut built_in = Self::BUILT_IN.into_iter();
        let known = built_in.find(|kind| String::from(*kind) == text);
        let own = text.strip_prefix(OWN).map(Self::own);
        known
            .or(own)
            .ok_or_else(|| serde::de::Error::custom("no such widget"))
    }
}

impl Kind {
    /// Keeps each name once for as long as the program runs, so that a kind
    /// stays as easy to pass on as a number.
    pub fn own(name: &str) -> Self {
        static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        let mut names = NAMES.lock().unwrap_or_else(|broken| broken.into_inner());
        let known = names.iter().find(|known| **known == name).copied();
        Self::Own(known.unwrap_or_else(|| {
            let name: &'static str = Box::leak(name.into());
            names.push(name);
            name
        }))
    }

    pub const BUILT_IN: [Self; 5] = [
        Self::Clock,
        Self::Weather,
        Self::Calendar,
        Self::Pc,
        Self::Cat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Weather => "Weather",
            Self::Calendar => "Calendar",
            Self::Pc => "This PC",
            Self::Cat => "Lucky cat",
            Self::Own(name) => name,
        }
    }
}

/// All widgets are as wide, so that they line up in a column.
const WIDE: i32 = 320;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    #[default]
    Card,
    /// Straight on the wallpaper, for a dark one.
    White,
    /// Straight on the wallpaper, for a light one.
    Dark,
}

/// Percent of the normal size.
pub const SIZES: [(u32, &str); 3] = [(80, "Small"), (100, "Normal"), (130, "Large")];

/// One widget as it is remembered, also while it is off the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub kind: Kind,
    pub on: bool,
    /// The top left corner in screen pixels; `None` until it was shown once.
    #[serde(default)]
    pub at: Option<(i32, i32)>,
    #[serde(default)]
    pub look: Look,
    #[serde(default = "normal")]
    pub size: u32,
}

impl Spot {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            on: false,
            at: None,
            look: Look::Card,
            size: normal(),
        }
    }
}

fn normal() -> u32 {
    100
}

/// One spot for each built-in kind, whatever the file says, then those of the
/// widgets from files.
pub fn read_spots(text: &str) -> Vec<Spot> {
    let saved: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    let mut saved: Vec<Spot> = saved
        .into_iter()
        .filter_map(|spot| serde_json::from_value(spot).ok())
        .collect();
    for spot in &mut saved {
        if !SIZES.iter().any(|(size, _)| *size == spot.size) {
            spot.size = normal();
        }
    }
    let find = |kind| {
        let known = saved.iter().find(|spot| spot.kind == kind).cloned();
        known.unwrap_or(Spot::new(kind))
    };
    let mut spots: Vec<Spot> = Kind::BUILT_IN.into_iter().map(find).collect();
    for spot in &saved {
        if !spots.iter().any(|known| known.kind == spot.kind) {
            spots.push(spot.clone());
        }
    }
    spots
}

pub fn write_spots(spots: &[Spot]) -> String {
    serde_json::to_string_pretty(spots).expect("spots are plain JSON")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn new(at: (i32, i32), size: (i32, i32)) -> Self {
        Self {
            left: at.0,
            top: at.1,
            right: at.0 + size.0,
            bottom: at.1 + size.1,
        }
    }

    fn touches(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// The same size, moved as little as needed to be inside `room`.
    pub fn inside(self, room: Self) -> (i32, i32) {
        let (wide, high) = (self.right - self.left, self.bottom - self.top);
        (
            self.left.min(room.right - wide).max(room.left),
            self.top.min(room.bottom - high).max(room.top),
        )
    }
}

/// The first free place: down the right side, then the column left of it.
/// With no place left, the top right corner.
pub fn free_place(size: (i32, i32), taken: &[Area], room: Area, gap: i32) -> (i32, i32) {
    let mut left = room.right - gap - size.0;
    while left >= room.left {
        let mut top = room.top + gap;
        while top + size.1 <= room.bottom {
            let here = Area::new((left, top), size);
            // One gap wider, so that neighbours keep their distance.
            let around = Area {
                left: here.left - gap + 1,
                top: here.top - gap + 1,
                right: here.right + gap - 1,
                bottom: here.bottom + gap - 1,
            };
            match taken.iter().find(|other| around.touches(other)) {
                None => return (left, top),
                Some(other) => top = other.bottom + gap,
            }
        }
        left -= size.0 + gap;
    }
    let corner = (room.right - gap - size.0, room.top + gap);
    Area::new(corner, size).inside(room)
}

/// Where a dragged widget lands: lined up with the screen's edge or with a
/// neighbour when it is within `reach` of that, else where it was let go.
pub fn snap(dragged: Area, others: &[Area], room: Area, gap: i32, reach: i32) -> (i32, i32) {
    let (wide, high) = (dragged.right - dragged.left, dragged.bottom - dragged.top);
    let mut across = vec![room.left + gap, room.right - gap - wide];
    let mut down = vec![room.top + gap, room.bottom - gap - high];
    for other in others {
        across.extend([other.left, other.right - wide]);
        across.extend([other.right + gap, other.left - gap - wide]);
        down.extend([other.top, other.bottom - high]);
        down.extend([other.bottom + gap, other.top - gap - high]);
    }
    let nearest = |lines: Vec<i32>, now: i32| {
        let near = lines.into_iter().min_by_key(|line| (line - now).abs());
        near.filter(|line| (line - now).abs() <= reach)
            .unwrap_or(now)
    };
    let at = (nearest(across, dragged.left), nearest(down, dragged.top));
    Area::new(at, (wide, high)).inside(room)
}

/// How busy the processor was between two readings of Windows' counters
/// (idle, kernel with idle in it, user), in percent.
pub fn busy(before: [u64; 3], after: [u64; 3]) -> u32 {
    let [idle, kernel, user] = [0, 1, 2].map(|part| after[part].wrapping_sub(before[part]));
    let all = kernel.saturating_add(user);
    if all == 0 || idle > all {
        return 0;
    }
    ((all - idle) as f64 * 100.0 / all as f64).round() as u32
}

pub const EXAMPLE_PC: [u32; 3] = [24, 58, 41];

/// What a widget shows. A widget is only drawn again when this changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Clock {
        hour: u32,
        minute: u32,
        date: String,
    },
    Weather(WeatherFace),
    Calendar(CalendarFace),
    /// Percent of the processor, the memory and the Windows drive.
    Pc([u32; 3]),
    /// The step of its movement; `None` at rest.
    Cat(Option<usize>),
    /// From a file: its lines, or what is wrong with it.
    Own(Result<Vec<own::Line>, String>),
}

impl Face {
    /// Width and height in 96-DPI pixels at normal size.
    pub fn size(&self) -> (i32, i32) {
        let high = match self {
            Self::Clock { .. } => 148,
            Self::Weather(_) => 280,
            Self::Calendar(_) => 344,
            Self::Pc(_) => 180,
            Self::Cat(_) => 260,
            Self::Own(Ok(lines)) => own::height(lines),
            Self::Own(Err(_)) => 120,
        };
        (WIDE, high)
    }

    pub fn clock(now: NaiveDateTime) -> Self {
        let time = now.time();
        let minutes = (time - NaiveTime::MIN).num_minutes() as u32;
        Self::Clock {
            hour: minutes / 60,
            minute: minutes % 60,
            date: now.format("%A %-d %B").to_string(),
        }
    }

    /// For the picker, while the widget itself has nothing to show yet.
    pub fn example(kind: Kind, now: NaiveDateTime) -> Self {
        match kind {
            Kind::Clock => Self::clock(now),
            Kind::Weather => Self::Weather(WeatherFace::Known {
                sky: Sky::Clear,
                night: false,
                temperature: "18°".into(),
                words: "Clear".into(),
                advice: "Dry for the next 24 hours".into(),
            }),
            Kind::Calendar => Self::Calendar(CalendarFace::new(now, Some(&[]))),
            Kind::Pc => Self::Pc(EXAMPLE_PC),
            Kind::Cat => Self::Cat(None),
            Kind::Own(_) => Self::Own(Ok(Vec::new())),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WeatherFace {
    /// The city is picked in Weather.
    NoCity,
    Asking,
    Failed(String),
    Known {
        sky: Sky,
        night: bool,
        temperature: String,
        words: String,
        advice: String,
    },
}

impl WeatherFace {
    /// `old` is true when newer questions got no answer.
    pub fn known(place: &Place, forecast: &Forecast, old: bool) -> Self {
        let now = &forecast.now;
        let advice = if old {
            format!("No connection since {}", weather_core::clock(&now.time))
        } else {
            forecast.advice()
        };
        Self::Known {
            sky: sky(now.code).0,
            night: !now.is_day,
            temperature: degrees(now.temperature),
            words: format!("{}, {}", place.name, sky(now.code).1.to_lowercase()),
            advice,
        }
    }
}

/// An event in local time.
#[derive(Clone, Debug, PartialEq)]
pub struct Appointment {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    pub title: String,
}

/// This month's events and those of the weeks after it, the soonest first.
pub fn appointments(calendar: &Calendar, zone: Tz, today: NaiveDate) -> Option<Vec<Appointment>> {
    let first = today.with_day(1).unwrap_or(today);
    let bound = |date| day_bounds(date, zone).map(|(start, _)| start);
    let (from, to) = (bound(first).ok()?, bound(first + Days::new(62)).ok()?);
    let found = calendar.occurrences_between(from, to, zone).ok()?;
    let local = |time: DateTime<Utc>| time.with_timezone(&zone).naive_local();
    let event = |event: Occurrence| Appointment {
        start: local(event.start),
        end: local(event.end),
        all_day: event.all_day(),
        title: event.event.summary,
    };
    Some(found.into_iter().map(event).collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalendarFace {
    pub month: String,
    pub today: u32,
    pub days: u32,
    /// Empty places before the 1st, in a week that starts on Monday.
    pub skip: u32,
    /// Days of this month with an event.
    pub marked: Vec<u32>,
    /// When and what, the soonest first. `None` when Calendar's files or the
    /// time zone could not be read: that is not an empty day.
    pub next: Option<Vec<(String, String)>>,
}

impl CalendarFace {
    pub fn new(now: NaiveDateTime, events: Option<&[Appointment]>) -> Self {
        let known = events.is_some();
        let events = events.unwrap_or_default();
        let today = now.date();
        let first = today.with_day(1).unwrap_or(today);
        let days = (28..=31).rev().find(|day| first.with_day(*day).is_some());
        let days = days.unwrap_or(28);
        let on = |day: u32| {
            let date = first.with_day(day).unwrap_or(first);
            let (from, to) = (date.and_time(NaiveTime::MIN), date + Days::new(1));
            let to = to.and_time(NaiveTime::MIN);
            let falls =
                |event: &Appointment| event.start < to && (event.end > from || event.start >= from);
            events.iter().any(falls)
        };
        let coming = events.iter().filter(|event| event.end > now);
        let next = coming
            .take(2)
            .map(|event| (when(event, now), event.title.clone()));
        Self {
            month: now.format("%B").to_string(),
            today: today.day(),
            days,
            skip: first.weekday().num_days_from_monday(),
            marked: (1..=days).filter(|day| on(*day)).collect(),
            next: known.then(|| next.collect()),
        }
    }
}

/// "Now", "14:30", "Tomorrow", "Fri 09:00" or "3 Jan".
fn when(event: &Appointment, now: NaiveDateTime) -> String {
    let away = (event.start.date() - now.date()).num_days();
    if away <= 0 && event.all_day {
        return "Today".into();
    }
    if event.start <= now {
        return "Now".into();
    }
    let format = match (away, event.all_day) {
        (0, _) => "%H:%M",
        (1, _) => "Tomorrow",
        (2..=6, true) => "%A",
        (2..=6, false) => "%a %H:%M",
        _ => "%-d %b",
    };
    event.start.format(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use daily_core::calendar::{Event, EventTime};

    const ROOM: Area = Area {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 700,
    };

    fn at(day: u32, hour: u32) -> NaiveDateTime {
        let date = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        date.and_hms_opt(hour, 5, 0).unwrap()
    }

    #[test]
    fn a_strange_file_still_gives_one_of_each() {
        for text in ["", "{}", "[]", "[1, {\"kind\": \"moon\", \"on\": true}]"] {
            let spots = read_spots(text);
            assert_eq!(spots.len(), Kind::BUILT_IN.len());
            assert!(spots.iter().all(|spot| !spot.on));
        }
        let mut spots = read_spots("");
        spots[2].on = true;
        spots[2].at = Some((-300, 40));
        spots[2].look = Look::White;
        spots[2].size = 130;
        assert_eq!(read_spots(&write_spots(&spots)), spots);
        let odd = read_spots(r#"[{"kind":"pc","on":true,"size":100000}]"#);
        assert!(odd[3].on && odd[3].size == 100);
        // One from a file is kept, also while its file is gone.
        let mut own = read_spots("");
        own.push(Spot::new(Kind::own("My tea")));
        assert_eq!(read_spots(&write_spots(&own)), own);
        assert_eq!(Kind::own("My tea").name(), "My tea");
    }

    #[test]
    fn new_widgets_fill_the_right_side_without_covering_each_other() {
        let mut taken = Vec::new();
        for _ in 0..4 {
            let place = free_place((320, 300), &taken, ROOM, 16);
            taken.push(Area::new(place, (320, 300)));
        }
        let places: Vec<_> = taken.iter().map(|area| (area.left, area.top)).collect();
        assert_eq!(places, [(664, 16), (664, 332), (328, 16), (328, 332)]);
        // Full: back to the corner, but still on the screen.
        assert_eq!(free_place((320, 300), &taken, ROOM, 16), (664, 16));
        assert_eq!(free_place((320, 900), &[], ROOM, 16), (664, 0));
    }

    #[test]
    fn a_dragged_widget_lines_up_with_what_is_near() {
        let other = Area::new((664, 16), (320, 148));
        let drop = |x, y| snap(Area::new((x, y), (320, 200)), &[other], ROOM, 16, 10);
        assert_eq!(drop(660, 175), (664, 180));
        assert_eq!(drop(400, 300), (400, 300));
        assert_eq!(drop(-900, 5000), (0, 500));
    }

    #[test]
    fn busy_is_a_share_of_the_time_that_passed() {
        assert_eq!(busy([0, 0, 0], [50, 75, 25]), 50);
        assert_eq!(busy([10, 10, 10], [10, 10, 10]), 0);
        // Counters that went back never show nonsense.
        assert!(busy([100, 200, 50], [90, 190, 40]) <= 100);
    }

    #[test]
    fn the_clock_names_the_day() {
        let face = Face::clock(at(23, 9));
        let Face::Clock { hour, minute, date } = face else {
            panic!()
        };
        assert_eq!(
            (hour, minute, date.as_str()),
            (9, 5, "Wednesday 23 December")
        );
    }

    #[test]
    fn reads_what_calendar_saved() {
        let folder = tempfile::tempdir().unwrap();
        let (events, reminders) = (folder.path().join("events"), folder.path().join("r.json"));
        let mut calendar = Calendar::open(events, reminders).unwrap();
        let zone = chrono_tz::Europe::Paris;
        let time = |hour| EventTime::Local(at(23, hour), zone);
        let event = Event::new("one@test", "Dentist", time(14), time(15));
        calendar.add_event(event, at(23, 8).and_utc()).unwrap();
        let found = appointments(&calendar, zone, at(23, 0).date()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start, found[0].all_day), (at(23, 14), false));
        assert_eq!(found[0].title, "Dentist");
    }

    #[test]
    fn the_month_marks_its_days_and_says_what_comes_next() {
        let event = |start, end, all_day, title: &str| Appointment {
            start,
            end,
            all_day,
            title: title.into(),
        };
        let midnight = |day| at(day, 0).date().and_time(NaiveTime::MIN);
        let events = [
            event(at(2, 8), at(2, 9), false, "Past"),
            event(midnight(22), midnight(25), true, "Trip"),
            event(at(23, 14), at(23, 15), false, "Dentist"),
            event(at(24, 9), at(24, 10), false, "Market"),
        ];
        let face = CalendarFace::new(at(23, 10), Some(&events));
        assert_eq!((face.today, face.days, face.skip), (23, 31, 1));
        // The all-day end is the first moment that is free again.
        assert_eq!(face.marked, [2, 22, 23, 24]);
        let next = [("Today", "Trip"), ("14:05", "Dentist")];
        let next = next.map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(face.next, Some(next.to_vec()));
        assert_eq!(CalendarFace::new(at(23, 10), None).next, None);

        let words = |start| when(&event(start, midnight(31), false, ""), at(23, 10));
        assert_eq!(words(at(23, 9)), "Now");
        assert_eq!(words(at(24, 9)), "Tomorrow");
        assert_eq!(words(at(26, 9)), "Sat 09:05");
        assert_eq!(words(at(31, 9)), "31 Dec");
    }
}
