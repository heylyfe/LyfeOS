//! What Weather asks Open-Meteo, how it reads the answers, and the words it
//! makes of them. No window and no network in here.

pub mod print;

use serde::{Deserialize, Serialize};

pub const GEOCODING_HOST: &str = "geocoding-api.open-meteo.com";
pub const FORECAST_HOST: &str = "api.open-meteo.com";
/// Cities offered when a name fits more than one.
pub const CHOICES: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    #[serde(default, rename = "admin1")]
    pub region: String,
    #[serde(default)]
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Place {
    pub fn short(&self) -> String {
        joined(&[&self.name, &self.country])
    }

    pub fn full(&self) -> String {
        joined(&[&self.name, &self.region, &self.country])
    }

    pub fn from_file(text: &str) -> Option<Self> {
        let place: Self = serde_json::from_str(text).ok()?;
        place.is_on_earth().then_some(place)
    }

    pub fn to_file(&self) -> String {
        serde_json::to_string_pretty(self).expect("a place is plain JSON")
    }

    fn is_on_earth(&self) -> bool {
        self.latitude.abs() <= 90.0 && self.longitude.abs() <= 180.0
    }
}

fn joined(parts: &[&str]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for part in parts {
        if !part.is_empty() && !kept.contains(part) {
            kept.push(part);
        }
    }
    kept.join(", ")
}

/// Splits "Paris, Texas" into the name to look up and what narrows it down.
fn split_query(query: &str) -> (&str, Vec<String>) {
    let mut parts = query.split(',').map(str::trim);
    let name = parts.next().unwrap_or_default();
    let rest = parts.filter(|part| !part.is_empty());
    (name, rest.map(str::to_lowercase).collect())
}

/// `None` when there is too little to look up.
pub fn search_path(query: &str) -> Option<String> {
    let (name, _) = split_query(query);
    if name.chars().count() < 2 {
        return None;
    }
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(format!(
        "/v1/search?name={encoded}&count=20&language=en&format=json"
    ))
}

pub fn read_places(json: &str, query: &str) -> Result<Vec<Place>, String> {
    #[derive(Deserialize)]
    struct Answer {
        // Missing when nothing was found.
        #[serde(default)]
        results: Vec<Place>,
    }
    let answer: Answer = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut places = answer.results;
    places.retain(Place::is_on_earth);
    let (_, narrow) = split_query(query);
    let fits = |place: &Place| {
        let full = place.full().to_lowercase();
        narrow.iter().all(|part| full.contains(part))
    };
    if places.iter().any(fits) {
        places.retain(fits);
    }
    // "Paris, France" means Paris, not every quarter whose name starts with it.
    let (name, _) = split_query(query);
    let exact = |place: &Place| place.name.to_lowercase() == name.to_lowercase();
    if !narrow.is_empty() && places.iter().any(exact) {
        places.retain(exact);
    }
    let mut seen = Vec::new();
    places.retain(|place| {
        let new = !seen.contains(&place.full());
        seen.push(place.full());
        new
    });
    places.truncate(CHOICES);
    Ok(places)
}

/// Open-Meteo corrects the temperature for the height of this exact spot, so
/// rounding it to a kilometre could be degrees off for a town in the mountains.
pub fn forecast_path(place: &Place) -> String {
    format!(
        "/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m\
         &hourly=temperature_2m,precipitation_probability,precipitation,weather_code\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset\
         &timezone=auto&forecast_days=7&forecast_hours=25",
        place.latitude, place.longitude
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Thunder,
}

/// The WMO weather codes that Open-Meteo uses, and what to call them.
pub fn sky(code: u32) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "Clear"),
        1 => (Sky::Clear, "Mostly clear"),
        2 => (Sky::Partly, "Partly cloudy"),
        45 | 48 => (Sky::Fog, "Fog"),
        51 | 53 | 55 => (Sky::Rain, "Drizzle"),
        56 | 57 => (Sky::Rain, "Freezing drizzle"),
        61 => (Sky::Rain, "Light rain"),
        63 => (Sky::Rain, "Rain"),
        65 => (Sky::Rain, "Heavy rain"),
        66 | 67 => (Sky::Rain, "Freezing rain"),
        71 => (Sky::Snow, "Light snow"),
        73 | 77 => (Sky::Snow, "Snow"),
        75 => (Sky::Snow, "Heavy snow"),
        80 | 81 => (Sky::Rain, "Showers"),
        82 => (Sky::Rain, "Heavy showers"),
        85 | 86 => (Sky::Snow, "Snow showers"),
        95.. => (Sky::Thunder, "Thunderstorm"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}

fn is_wet(sky: Sky) -> bool {
    matches!(sky, Sky::Rain | Sky::Snow | Sky::Thunder)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    /// Local time there, as `2026-12-22T14:15`.
    pub time: String,
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: f64,
    pub wind: f64,
    pub code: u32,
    pub is_day: bool,
}

/// The rain values are for the hour that ends at `time`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    pub time: String,
    pub temperature: f64,
    pub rain_chance: Option<f64>,
    pub rain: f64,
    pub code: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: String,
    pub code: u32,
    pub low: f64,
    pub high: f64,
    pub rain_chance: Option<f64>,
    pub sunrise: String,
    pub sunset: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    pub now: Now,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

impl Forecast {
    pub fn read(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Answer {
            current: Current,
            hourly: Hourly,
            daily: Daily,
        }
        #[derive(Deserialize)]
        struct Current {
            time: String,
            temperature_2m: f64,
            apparent_temperature: f64,
            relative_humidity_2m: f64,
            is_day: u8,
            weather_code: u32,
            wind_speed_10m: f64,
        }
        #[derive(Deserialize)]
        struct Hourly {
            time: Vec<String>,
            temperature_2m: Vec<Option<f64>>,
            precipitation_probability: Vec<Option<f64>>,
            precipitation: Vec<Option<f64>>,
            weather_code: Vec<Option<u32>>,
        }
        #[derive(Deserialize)]
        struct Daily {
            time: Vec<String>,
            weather_code: Vec<Option<u32>>,
            temperature_2m_max: Vec<Option<f64>>,
            temperature_2m_min: Vec<Option<f64>>,
            precipitation_probability_max: Vec<Option<f64>>,
            sunrise: Vec<Option<String>>,
            sunset: Vec<Option<String>>,
        }
        /// A missing value and a list that is too short are the same thing.
        fn at<T: Clone>(list: &[Option<T>], index: usize) -> Option<T> {
            list.get(index).cloned().flatten()
        }
        let answer: Answer = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let (now, hourly, daily) = (answer.current, answer.hourly, answer.daily);
        // An hour or a day without its temperature ends the forecast there.
        let hours: Vec<Hour> = (0..hourly.time.len())
            .map_while(|index| {
                Some(Hour {
                    time: hourly.time[index].clone(),
                    temperature: at(&hourly.temperature_2m, index)?,
                    rain_chance: at(&hourly.precipitation_probability, index),
                    rain: at(&hourly.precipitation, index).unwrap_or(0.0),
                    code: at(&hourly.weather_code, index)?,
                })
            })
            .collect();
        let days: Vec<Day> = (0..daily.time.len())
            .map_while(|index| {
                Some(Day {
                    date: daily.time[index].clone(),
                    code: at(&daily.weather_code, index)?,
                    low: at(&daily.temperature_2m_min, index)?,
                    high: at(&daily.temperature_2m_max, index)?,
                    rain_chance: at(&daily.precipitation_probability_max, index),
                    sunrise: at(&daily.sunrise, index).unwrap_or_default(),
                    sunset: at(&daily.sunset, index).unwrap_or_default(),
                })
            })
            .collect();
        if hours.len() < 2 || days.is_empty() {
            return Err("the forecast is empty".into());
        }
        Ok(Self {
            now: Now {
                time: now.time,
                temperature: now.temperature_2m,
                feels_like: now.apparent_temperature,
                humidity: now.relative_humidity_2m,
                wind: now.wind_speed_10m,
                code: now.weather_code,
                is_day: now.is_day != 0,
            },
            hours,
            days,
        })
    }

    /// The one thing people open a weather app for.
    pub fn advice(&self) -> String {
        // Each hour covers the time from the one before it.
        let wet = |hour: &Hour| hour.rain >= 0.1 && hour.rain_chance.unwrap_or(100.0) >= 40.0;
        let coming = &self.hours[1..];
        let start = |index: usize| self.moment(&self.hours[index].time);
        let kind = |sky: Sky| match sky {
            Sky::Snow => "Snow",
            Sky::Thunder => "Thunderstorms",
            _ => "Rain",
        };
        let (sky_now, _) = sky(self.now.code);
        if is_wet(sky_now) {
            let kind = kind(sky_now);
            return match coming.iter().position(|hour| !wet(hour)) {
                Some(0) => format!("{kind} should stop within the hour"),
                Some(index) => format!("{kind} until about {}", start(index)),
                None => format!("{kind} for the next 24 hours"),
            };
        }
        let Some(index) = coming.iter().position(wet) else {
            return "Dry for the next 24 hours".into();
        };
        let when = match index {
            0 => "within the hour".into(),
            _ => format!("from about {}", start(index)),
        };
        match kind(sky(coming[index].code).0) {
            "Rain" => format!("Rain {when}. Take an umbrella"),
            kind => format!("{kind} {when}"),
        }
    }

    fn moment(&self, time: &str) -> String {
        let clock = clock(time);
        if time.get(..10) == self.now.time.get(..10) {
            clock.into()
        } else {
            format!("{clock} tomorrow")
        }
    }

    /// "08:41 to 16:56", unless the sun stays up or down all day.
    pub fn sun(&self) -> Option<String> {
        let day = &self.days[0];
        let today = |time: &str| time.len() == 16 && time.starts_with(&day.date);
        (today(&day.sunrise) && today(&day.sunset) && day.sunrise < day.sunset)
            .then(|| format!("{} to {}", clock(&day.sunrise), clock(&day.sunset)))
    }

    /// The highest chance of rain in the hours to come.
    pub fn top_rain_chance(&self) -> Option<f64> {
        let chances = self.hours[1..].iter().filter_map(|hour| hour.rain_chance);
        chances.reduce(f64::max)
    }

    // What a screen reader says where the window shows a drawing.

    pub fn now_in_words(&self) -> String {
        let now = &self.now;
        let mut words = format!(
            "{}, {}. Feels like {}. {}. Wind {}. Humidity {}.",
            degrees(now.temperature),
            sky(now.code).1,
            degrees(now.feels_like),
            self.advice(),
            wind(now.wind),
            percent(now.humidity),
        );
        if let Some(sun) = self.sun() {
            words.push_str(&format!(" Sun {sun}."));
        }
        words
    }

    pub fn hours_in_words(&self) -> String {
        let hours = self.hours.iter().step_by(3).map(|hour| {
            let mut words = format!("{} {}", clock(&hour.time), degrees(hour.temperature));
            if let Some(chance) = hour.rain_chance {
                words.push_str(&format!(", {} rain chance", percent(chance)));
            }
            words
        });
        let hours: Vec<String> = hours.collect();
        format!("Next 24 hours. {}.", hours.join(". "))
    }

    pub fn day_in_words(&self, index: usize) -> String {
        let day = &self.days[index];
        let mut words = format!(
            "{}. {}. {} to {}",
            day_name(index, &day.date),
            sky(day.code).1,
            degrees(day.low),
            degrees(day.high)
        );
        if let Some(chance) = day.rain_chance {
            words.push_str(&format!(", {} rain chance", percent(chance)));
        }
        words
    }
}

/// `14:15` out of `2026-12-22T14:15`.
pub fn clock(time: &str) -> &str {
    time.get(11..16).unwrap_or(time)
}

pub fn degrees(value: f64) -> String {
    format!("{}°", value.round() as i32)
}

pub fn percent(value: f64) -> String {
    format!("{}%", value.round() as i32)
}

pub fn wind(value: f64) -> String {
    format!("{} km/h", value.round() as i32)
}

pub fn day_name(index: usize, date: &str) -> &'static str {
    const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    if index == 0 {
        return "Today";
    }
    let mut parts = date.split('-').map(|part| part.parse::<usize>().ok());
    let (Some(Some(mut year)), Some(Some(month @ 1..=12)), Some(Some(day))) =
        (parts.next(), parts.next(), parts.next())
    else {
        return "";
    };
    // Sakamoto's method.
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month - 1];
    if month < 3 {
        year -= 1;
    }
    NAMES[(year + year / 4 - year / 100 + year / 400 + shift + day) % 7]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forecast(now: u32, wet: std::ops::Range<usize>, code: u32) -> Forecast {
        let hours = (0..25).map(|index| Hour {
            time: format!(
                "2026-12-{}T{:02}:00",
                22 + (14 + index) / 24,
                (14 + index) % 24
            ),
            temperature: 5.0,
            rain_chance: Some(if wet.contains(&index) { 80.0 } else { 10.0 }),
            rain: if wet.contains(&index) { 0.6 } else { 0.0 },
            code: if wet.contains(&index) { code } else { 3 },
        });
        Forecast {
            now: Now {
                time: "2026-12-22T14:15".into(),
                temperature: -0.3,
                feels_like: -3.6,
                humidity: 81.0,
                wind: 14.2,
                code: now,
                is_day: true,
            },
            hours: hours.collect(),
            days: vec![Day {
                date: "2026-12-22".into(),
                code: 61,
                low: 2.0,
                high: 7.0,
                rain_chance: Some(80.0),
                sunrise: "2026-12-22T08:41".into(),
                sunset: "2026-12-22T16:56".into(),
            }],
        }
    }

    #[test]
    fn advice_says_when_the_weather_turns() {
        let says = |now, wet, code| forecast(now, wet, code).advice();
        assert_eq!(says(3, 0..0, 0), "Dry for the next 24 hours");
        // Rain in the hour that ends at 18:00 starts at 17:00.
        assert_eq!(says(3, 4..6, 61), "Rain from about 17:00. Take an umbrella");
        assert_eq!(says(3, 1..3, 61), "Rain within the hour. Take an umbrella");
        assert_eq!(says(3, 12..14, 73), "Snow from about 01:00 tomorrow");
        assert_eq!(says(61, 0..4, 61), "Rain until about 17:00");
        assert_eq!(
            says(95, 0..1, 95),
            "Thunderstorms should stop within the hour"
        );
        assert_eq!(says(61, 0..25, 61), "Rain for the next 24 hours");
        // The current hour lies behind us.
        assert_eq!(says(3, 0..1, 61), "Dry for the next 24 hours");
    }

    #[test]
    fn numbers_and_names_read_well() {
        assert_eq!(degrees(-0.3), "0°");
        assert_eq!(degrees(-3.6), "-4°");
        assert_eq!(day_name(0, "2026-12-22"), "Today");
        assert_eq!(day_name(1, "2026-12-23"), "Wed");
        assert_eq!(day_name(3, "2028-02-29"), "Tue");
        assert_eq!(day_name(3, "nonsense"), "");
        let mut forecast = forecast(3, 0..0, 0);
        assert_eq!(forecast.sun().unwrap(), "08:41 to 16:56");
        forecast.days[0].sunrise = "1970-01-01T00:00".into();
        assert_eq!(forecast.sun(), None);
    }

    #[test]
    fn cities_are_found_and_narrowed() {
        assert_eq!(search_path(" a "), None);
        let path = search_path("São Paulo, Brazil").unwrap();
        assert!(path.starts_with("/v1/search?name=S%C3%A3o%20Paulo&"));
        let json = r#"{"results":[
            {"name":"Paris","latitude":48.85341,"longitude":2.3488,"country":"France","admin1":"Île-de-France Region","population":2138551},
            {"name":"Paris","latitude":33.66094,"longitude":-95.55551,"country":"United States","admin1":"Texas"},
            {"name":"Paris","latitude":33.6,"longitude":-95.5,"country":"United States","admin1":"Texas"},
            {"name":"Nowhere","latitude":933.6,"longitude":0}]}"#;
        assert_eq!(read_places(json, "Paris").unwrap().len(), 2);
        let texas = read_places(json, "paris, texas").unwrap();
        assert_eq!(texas.len(), 1);
        assert_eq!(texas[0].full(), "Paris, Texas, United States");
        assert_eq!(texas[0].short(), "Paris, United States");
        let quarter = json.replacen("\"Paris\"", "\"Paris 15\"", 2);
        assert_eq!(read_places(&quarter, "Paris").unwrap().len(), 3);
        assert_eq!(read_places(&quarter, "Paris, Texas").unwrap().len(), 1);
        assert_eq!(read_places(json, "Paris, Mars").unwrap().len(), 2);
        assert!(forecast_path(&texas[0]).contains("latitude=33.6609&longitude=-95.5555&"));
        assert_eq!(
            read_places(r#"{"generationtime_ms":0.1}"#, "zz"),
            Ok(vec![])
        );
        assert_eq!(
            Place::from_file(&texas[0].to_file()),
            Some(texas[0].clone())
        );
        assert_eq!(Place::from_file("{"), None);
    }

    #[test]
    fn a_forecast_survives_gaps_but_not_nonsense() {
        let json = r#"{
            "current":{"time":"2026-12-22T14:15","interval":900,"temperature_2m":6.4,"apparent_temperature":3.1,"relative_humidity_2m":81,"is_day":1,"weather_code":61,"wind_speed_10m":14.2},
            "hourly":{"time":["2026-12-22T14:00","2026-12-22T15:00","2026-12-22T16:00"],"temperature_2m":[6.4,6.0,null],"precipitation_probability":[null,55,60],"precipitation":[0.2,null,0.1],"weather_code":[61,61,61]},
            "daily":{"time":["2026-12-22"],"weather_code":[61],"temperature_2m_max":[7.0],"temperature_2m_min":[2.1],"precipitation_probability_max":[null],"sunrise":["2026-12-22T08:41"],"sunset":["2026-12-22T16:56"]}}"#;
        let forecast = Forecast::read(json).unwrap();
        assert_eq!(forecast.hours.len(), 2);
        assert_eq!(forecast.top_rain_chance(), Some(55.0));
        assert_eq!(forecast.day_in_words(0), "Today. Light rain. 2° to 7°");
        assert!(Forecast::read(&json.replace("6.0,null", "null,null")).is_err());
        assert!(Forecast::read(r#"{"error":true,"reason":"no"}"#).is_err());
    }
}
