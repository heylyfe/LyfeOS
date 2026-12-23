//! File dates. A zip keeps the clock on the wall where it was made, without
//! saying where that was, so it is read and written as local time.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::extra_fields::ExtraField;
use zip::DateTime;

pub(crate) fn from_unix(seconds: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// When a zip entry was changed. Many zips also hold the exact time.
pub(crate) fn of_zip<R: std::io::Read>(entry: &zip::read::ZipFile<'_, R>) -> Option<SystemTime> {
    let exact = entry.extra_data_fields().find_map(|field| match field {
        ExtraField::ExtendedTimestamp(times) => times.mod_time(),
        _ => None,
    });
    match exact {
        Some(seconds) => from_unix(seconds.into()),
        None => from_unix(local_to_utc(wall_seconds(entry.last_modified()?)?)?),
    }
}

/// `time` for a zip: local, in steps of two seconds, from 1980 on.
pub(crate) fn to_zip(time: SystemTime) -> Option<DateTime> {
    wall_time(utc_to_local(
        time.duration_since(UNIX_EPOCH).ok()?.as_secs(),
    )?)
}

fn days_before_year(year: u64) -> u64 {
    let leap_days = |year: u64| year / 4 - year / 100 + year / 400;
    (year - 1970) * 365 + leap_days(year - 1) - leap_days(1969)
}

fn month_lengths(year: u64) -> [u64; 12] {
    let february = if days_before_year(year + 1) - days_before_year(year) == 366 {
        29
    } else {
        28
    };
    [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}

/// Seconds since 1970 as if the wall clock ran on UTC.
fn wall_seconds(time: DateTime) -> Option<u64> {
    let (year, month) = (u64::from(time.year()), usize::from(time.month()));
    let before = month_lengths(year)
        .get(..month.checked_sub(1)?)?
        .iter()
        .sum::<u64>();
    let days = days_before_year(year) + before + u64::from(time.day().checked_sub(1)?);
    let (hour, minute) = (u64::from(time.hour()), u64::from(time.minute()));
    Some(days * 86_400 + hour * 3600 + minute * 60 + u64::from(time.second()))
}

fn wall_time(seconds: u64) -> Option<DateTime> {
    let days = seconds / 86_400;
    let mut year = 1970 + days / 366;
    while days_before_year(year + 1) <= days {
        year += 1;
    }
    let mut days = days - days_before_year(year);
    let mut month = 1;
    for length in month_lengths(year) {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let of_day = |unit: u64, limit: u64| (seconds / unit % limit) as u8;
    DateTime::from_date_and_time(
        year.try_into().ok()?,
        month,
        days as u8 + 1,
        of_day(3600, 24),
        of_day(60, 60),
        of_day(1, 60),
    )
    .ok()
}

#[cfg(not(windows))]
fn local_to_utc(seconds: u64) -> Option<u64> {
    Some(seconds)
}

#[cfg(not(windows))]
fn utc_to_local(seconds: u64) -> Option<u64> {
    Some(seconds)
}

#[cfg(windows)]
use on_windows::{local_to_utc, utc_to_local};

#[cfg(windows)]
#[allow(unsafe_code)]
mod on_windows {
    use std::ptr::null;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
        TzSpecificLocalTimeToSystemTime,
    };

    /// 1970 in the seconds since 1601 that Windows counts.
    const EPOCH: u64 = 11_644_473_600;

    /// Follows the summer time of that date, not of today.
    pub fn local_to_utc(seconds: u64) -> Option<u64> {
        convert(seconds, |from, to| unsafe {
            TzSpecificLocalTimeToSystemTime(null(), from, to)
        })
    }

    pub fn utc_to_local(seconds: u64) -> Option<u64> {
        convert(seconds, |from, to| unsafe {
            SystemTimeToTzSpecificLocalTime(null(), from, to)
        })
    }

    fn convert(
        seconds: u64,
        shift: impl Fn(*const SYSTEMTIME, *mut SYSTEMTIME) -> BOOL,
    ) -> Option<u64> {
        let ticks = seconds.checked_add(EPOCH)?.checked_mul(10_000_000)?;
        let mut file = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let (mut from, mut to) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let done = unsafe {
            FileTimeToSystemTime(&file, &mut from) != 0
                && shift(&from, &mut to) != 0
                && SystemTimeToFileTime(&to, &mut file) != 0
        };
        let ticks = u64::from(file.dwHighDateTime) << 32 | u64::from(file.dwLowDateTime);
        done.then(|| (ticks / 10_000_000).checked_sub(EPOCH))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right_around_leap_days() {
        for (seconds, (year, month, day, hour, minute)) in [
            (951_782_400, (2000, 2, 29, 0, 0)),
            (1_709_251_140, (2024, 2, 29, 23, 59)),
            (1_735_689_540, (2024, 12, 31, 23, 59)),
            (4_107_542_400, (2100, 3, 1, 0, 0)),
        ] {
            let time = wall_time(seconds).unwrap();
            let date = (time.year(), time.month(), time.day());
            assert_eq!(date, (year, month, day));
            assert_eq!((time.hour(), time.minute()), (hour, minute));
            assert_eq!(wall_seconds(time), Some(seconds));
            assert_eq!(utc_to_local(seconds).and_then(local_to_utc), Some(seconds));
        }
        assert!(to_zip(UNIX_EPOCH).is_none());
    }
}
