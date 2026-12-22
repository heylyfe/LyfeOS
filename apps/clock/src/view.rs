//! What the window shows, worked out without Windows so it can be tested.

use chrono::{DateTime, Datelike, Offset, Timelike, Utc};
use chrono_tz::{Tz, TZ_VARIANTS};
use daily_core::clock::AlarmRepeat;

pub const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Hours of the sky strip before the current one.
pub const HOURS_BEFORE: i64 = 8;

/// `7:30`, `07.30`, `730` or `7`, as a minute of the day.
pub fn minute_of_day(text: &str) -> Option<u32> {
    let text = text.trim();
    let (hour, minute) = match text.split_once([':', '.', 'h']) {
        Some((hour, "")) => (hour, "0"),
        Some(parts) => parts,
        None if text.is_ascii() && text.len() > 2 => text.split_at(text.len() - 2),
        None => (text, "0"),
    };
    let number = |part: &str, limit: u32| {
        let digits = part.len() <= 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse::<u32>()
            .ok()
            .filter(|value| digits && *value < limit)
    };
    Some(number(hour, 24)? * 60 + number(minute, 60)?)
}

/// The dial's minute under a point, seen from the middle. The top is 60.
pub fn dial_minute(x: f32, y: f32) -> u32 {
    let turn = x.atan2(-y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    match (turn * 60.0).round() as u32 {
        0 => 60,
        minute => minute,
    }
}

/// `4:05`, or `1:04:05` from an hour up.
pub fn short_time(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn at(unix_ms: u64, zone: Tz) -> DateTime<Tz> {
    DateTime::<Utc>::from_timestamp_millis(unix_ms as i64)
        .unwrap_or_default()
        .with_timezone(&zone)
}

pub fn city(zone: Tz) -> String {
    let name = zone.name();
    name.rsplit('/').next().unwrap_or(name).replace('_', " ")
}

/// The time zone for what someone typed: a city, or the zone's full name.
pub fn find_zone(text: &str) -> Option<Tz> {
    let wanted = text.trim().to_lowercase().replace(' ', "_");
    if wanted.is_empty() {
        return None;
    }
    let find = |fits: &dyn Fn(&str) -> bool| {
        TZ_VARIANTS
            .iter()
            .copied()
            .find(|zone| fits(&zone.name().to_lowercase()))
    };
    let last = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
    find(&|name| name == wanted)
        .or_else(|| find(&|name| last(name) == wanted))
        .or_else(|| find(&|name| wanted.len() > 2 && last(name).starts_with(&wanted)))
}

/// `Tomorrow, 8 h ahead`: a place's clock beside the one here.
pub fn beside(here: DateTime<Tz>, there: DateTime<Tz>) -> String {
    let day = match there.num_days_from_ce() - here.num_days_from_ce() {
        0 => "Today",
        days if days > 0 => "Tomorrow",
        _ => "Yesterday",
    };
    let seconds = |time: &DateTime<Tz>| time.offset().fix().local_minus_utc();
    let minutes = (seconds(&there) - seconds(&here)) / 60;
    let side = if minutes > 0 { "ahead" } else { "behind" };
    match (minutes.abs() / 60, minutes.abs() % 60) {
        (0, 0) => format!("{day}, same time"),
        (0, rest) => format!("{day}, {rest} min {side}"),
        (hours, 0) => format!("{day}, {hours} h {side}"),
        (hours, rest) => format!("{day}, {hours} h {rest} min {side}"),
    }
}

/// The part of the day an hour falls in, for the sky strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Night,
    Dawn,
    Day,
    Dusk,
}

/// The strip for one place: 24 hours, the current one after `HOURS_BEFORE`.
pub fn sky(unix_ms: u64, zone: Tz) -> [Sky; 24] {
    const HOUR: i64 = 3_600_000;
    let first = unix_ms as i64 / HOUR - HOURS_BEFORE;
    std::array::from_fn(|index| {
        // The middle of the hour, for places half an hour off.
        let middle = (first + index as i64) * HOUR + HOUR / 2;
        match at(middle.max(0) as u64, zone).hour() {
            6..=7 => Sky::Dawn,
            8..=17 => Sky::Day,
            18..=20 => Sky::Dusk,
            _ => Sky::Night,
        }
    })
}

/// `Every day`, `Weekdays`, `Mon, Wed`, or the day a single alarm rings.
pub fn alarm_days(repeat: Option<&AlarmRepeat>, now: DateTime<Tz>, rings: DateTime<Tz>) -> String {
    let Some(repeat) = repeat else {
        return match rings.num_days_from_ce() - now.num_days_from_ce() {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            _ => rings.format("%A %-d %B").to_string(),
        };
    };
    let days: Vec<u8> = repeat.weekdays.iter().copied().collect();
    match days.as_slice() {
        [0, 1, 2, 3, 4, 5, 6] => "Every day".into(),
        [0, 1, 2, 3, 4] => "Weekdays".into(),
        [5, 6] => "Weekends".into(),
        days => days
            .iter()
            .filter_map(|day| DAYS.get(usize::from(*day)))
            .map(|day| &day[..3])
            .collect::<Vec<_>>()
            .join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-22 15:30 UTC
    const NOW: u64 = 1_797_953_400_000;

    #[test]
    fn reads_times_people_type() {
        for (text, minute) in [("7:30", 450), ("07.30", 450), ("730", 450), ("7", 420)] {
            assert_eq!(minute_of_day(text), Some(minute), "{text}");
        }
        assert_eq!(minute_of_day("23:59"), Some(1439));
        for text in ["", "24:00", "7:60", "+7:30", "a", "12345", "é30"] {
            assert_eq!(minute_of_day(text), None, "{text}");
        }
    }

    #[test]
    fn the_dial_starts_at_the_top_and_goes_clockwise() {
        assert_eq!(dial_minute(0.0, -9.0), 60);
        assert_eq!(dial_minute(9.0, 0.0), 15);
        assert_eq!(dial_minute(0.0, 9.0), 30);
        assert_eq!(dial_minute(-9.0, 0.0), 45);
    }

    #[test]
    fn finds_a_place_by_city() {
        assert_eq!(find_zone("tokyo"), Some(Tz::Asia__Tokyo));
        assert_eq!(find_zone(" New York "), Some(Tz::America__New_York));
        assert_eq!(find_zone("Europe/Paris"), Some(Tz::Europe__Paris));
        assert_eq!(find_zone("atlantis"), None);
        assert_eq!(find_zone(" "), None);
        assert_eq!(city(Tz::America__New_York), "New York");
    }

    #[test]
    fn compares_places_with_here() {
        let here = at(NOW, Tz::Europe__Paris);
        let line = |zone| beside(here, at(NOW, zone));
        assert_eq!(line(Tz::Asia__Tokyo), "Tomorrow, 8 h ahead");
        assert_eq!(line(Tz::America__New_York), "Today, 6 h behind");
        assert_eq!(line(Tz::Asia__Kolkata), "Today, 4 h 30 min ahead");
        assert_eq!(line(Tz::Europe__Berlin), "Today, same time");
    }

    #[test]
    fn the_sky_strip_lines_up_with_now() {
        let paris = sky(NOW, Tz::Europe__Paris);
        assert_eq!(paris[HOURS_BEFORE as usize], Sky::Day); // 16:30
        assert_eq!(paris[HOURS_BEFORE as usize + 3], Sky::Dusk); // 19:30
        assert_eq!(sky(NOW, Tz::Asia__Tokyo)[HOURS_BEFORE as usize], Sky::Night);
    }

    #[test]
    fn names_the_days_an_alarm_rings() {
        let now = at(NOW, Tz::UTC);
        let days = |days: &[u8]| {
            let repeat = AlarmRepeat {
                weekdays: days.iter().copied().collect(),
                timezone: "UTC".into(),
                minute_of_day: 0,
            };
            alarm_days(Some(&repeat), now, now)
        };
        assert_eq!(days(&[0, 1, 2, 3, 4]), "Weekdays");
        assert_eq!(days(&[2, 0]), "Mon, Wed");
        let tomorrow = at(NOW + 86_400_000, Tz::UTC);
        assert_eq!(alarm_days(None, now, tomorrow), "Tomorrow");
    }

    #[test]
    fn shortens_a_length_of_time() {
        assert_eq!(short_time(245), "04:05");
        assert_eq!(short_time(3845), "1:04:05");
    }
}
