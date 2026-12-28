use std::fmt;
use std::str::FromStr;
use std::time::SystemTime;

use crate::Error;

const DAY: i64 = 24 * 60 * 60;
/// The local times from the year 1 to the year 9999, as [`DateTime::local`] counts them.
const YEARS: std::ops::Range<i64> = days(1, 1, 1) * DAY..days(10_000, 1, 1) * DAY;

/// A date and time with nanoseconds, and with its time zone if this is known, e.g. `+01:00`.
///
/// Two of them are equal if the date, the time and the time zone are the same. To find out which
/// one is earlier, compare their [`timestamp_nanos`](Self::timestamp_nanos).
///
/// To exchange it with a crate for dates, use its text, which has the form of RFC 3339 if there is
/// a time zone.
///
/// # Examples
///
/// ```
/// use bimrails_bcf::{DateTime, Error};
///
/// fn main() -> Result<(), Error> {
///     let berlin: DateTime = "2026-12-31T09:30:00+01:00".parse()?;
///     let utc: DateTime = "2026-12-31T08:30:00Z".parse()?;
///     assert_ne!(berlin, utc);
///     assert_eq!(berlin.timestamp_nanos(), utc.timestamp_nanos());
///     assert_eq!(berlin.to_string(), "2026-12-31T09:30:00+01:00");
///     Ok(())
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DateTime {
    /// The seconds from the start of 1970 to this time, both on the same clock.
    local: i64,
    nanosecond: u32,
    /// The minutes that the clock is ahead of UTC.
    offset: Option<i32>,
}

impl DateTime {
    /// Returns the current time in UTC, without fractions of a second.
    #[must_use]
    pub fn now() -> Self {
        let elapsed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let seconds = elapsed.map_or(0, |it| it.as_secs());
        Self {
            local: seconds.try_into().unwrap_or_default(),
            nanosecond: 0,
            offset: Some(0),
        }
    }

    /// Returns the nanoseconds since the start of 1970 in UTC.
    ///
    /// A time without a time zone counts as UTC, as in the documentation of BCF 3.0.
    #[must_use]
    pub fn timestamp_nanos(self) -> i128 {
        let seconds = self.local - i64::from(self.offset.unwrap_or(0)) * 60;
        i128::from(seconds) * 1_000_000_000 + i128::from(self.nanosecond)
    }

    fn read(text: &str) -> Option<Self> {
        let text = text.trim_ascii();
        let (date, rest) = text.split_at_checked(10)?;
        let mut parts = date.split('-');
        let year = digits(parts.next()?, 4)?;
        let (month, day) = (digits(parts.next()?, 2)?, digits(parts.next()?, 2)?);
        let start = days(year, month, day);
        // Any other number of a month or day is another date, e.g. February 30.
        if year < 1 || parts.next().is_some() || date_of(start) != (year, month, day) {
            return None;
        }
        // Some programs write only the date if the time does not matter.
        let time = if rest.is_empty() { "T00:00" } else { rest };
        let (time, offset) = split_offset(time.strip_prefix(['T', 't', ' '])?)?;
        let (clock, fraction) = time.split_once('.').unwrap_or((time, "0"));
        let mut parts = clock.split(':').map(|part| digits(part, 2));
        let (hour, minute) = (parts.next()??, parts.next()??);
        let second = match parts.next() {
            Some(second) => second?,
            // The fraction would be that of a minute.
            None if time.contains('.') => return None,
            None => 0,
        };
        let nanosecond = nanoseconds(fraction)?;
        // The time 24:00:00 is the end of the day.
        let is_end = (hour, minute, second, nanosecond) == (24, 0, 0, 0);
        if parts.next().is_some() || (hour > 23 && !is_end) || minute > 59 || second > 59 {
            return None;
        }
        let local = start * DAY + (hour * 60 + minute) * 60 + second;
        YEARS.contains(&local).then_some(Self {
            local,
            nanosecond,
            offset,
        })
    }
}

impl FromStr for DateTime {
    type Err = Error;

    /// Reads a date and time as in XML, e.g. `2026-12-31T09:30:00+01:00`.
    ///
    /// The time zone, the seconds and the whole time can be missing. A time zone without a
    /// colon and a space instead of the `T` are allowed too.
    ///
    /// The years 1 to 9999 and time zones up to 14 hours from UTC are possible. The time
    /// `24:00:00` becomes the start of the next day, and digits after the ninth of a second are
    /// left out.
    fn from_str(text: &str) -> Result<Self, Error> {
        let reason = "must be a date and time such as 2026-12-31T09:30:00Z";
        Self::read(text).ok_or_else(|| Error::new(format!("`{text}`"), reason))
    }
}

/// Writes the date and time as in XML, e.g. `2026-12-31T09:30:00+01:00`.
impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = date_of(self.local.div_euclid(DAY));
        let time = self.local.rem_euclid(DAY);
        let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
        let fraction = match self.nanosecond {
            0 => String::new(),
            nanosecond => format!(".{nanosecond:09}"),
        };
        let fraction = fraction.trim_end_matches('0');
        let zone = match self.offset {
            None => String::new(),
            Some(0) => "Z".to_owned(),
            Some(offset) => {
                let sign = if offset < 0 { '-' } else { '+' };
                let offset = offset.abs();
                format!("{sign}{:02}:{:02}", offset / 60, offset % 60)
            }
        };
        f.pad(&format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}{zone}"
        ))
    }
}

impl fmt::Debug for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DateTime({self})")
    }
}

/// The time without its difference to UTC, and this in minutes.
fn split_offset(text: &str) -> Option<(&str, Option<i32>)> {
    if let Some(time) = text.strip_suffix(['Z', 'z']) {
        return Some((time, Some(0)));
    }
    let Some(at) = text.find(['+', '-']) else {
        return Some((text, None));
    };
    let (time, offset) = text.split_at(at);
    let (sign, offset) = offset.split_at(1);
    let (hours, minutes) = match offset.split_once(':') {
        Some(parts) => parts,
        None => offset.split_at_checked(2)?,
    };
    let (hours, minutes) = (digits(hours, 2)?, digits(minutes, 2)?);
    let offset = i32::try_from(hours * 60 + minutes).ok()?;
    // XML has the same limit.
    let is_right = minutes < 60 && offset <= 14 * 60;
    is_right.then_some((time, Some(if sign == "-" { -offset } else { offset })))
}

/// The nanoseconds in the digits after the point. The digits after the ninth are left out.
fn nanoseconds(fraction: &str) -> Option<u32> {
    if fraction.is_empty() || !fraction.bytes().all(|it| it.is_ascii_digit()) {
        return None;
    }
    let digits = &fraction[..fraction.len().min(9)];
    format!("{digits:0<9}").parse().ok()
}

/// A number with exactly this many digits.
fn digits(text: &str, count: usize) -> Option<i64> {
    let is_right = text.len() == count && text.bytes().all(|it| it.is_ascii_digit());
    is_right.then(|| text.parse().ok())?
}

// Both functions count the years from March 1, so that the leap day is the last day of a year.
// 400 years always have 146,097 days, and 719,468 days lie between March 1 of the year 0 and
// January 1, 1970.

/// The days from January 1, 1970 to a date.
const fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month > 2 { year } else { year - 1 };
    let month = (month + 9) % 12;
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leap_days + (153 * month + 2) / 5 + day - 1 - 719_468
}

/// The year, month and day of a number of days from January 1, 1970.
const fn date_of(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (year * 365 + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let year = era * 400 + year;
    if month < 10 {
        (year, month + 3, day)
    } else {
        (year + 1, month - 9, day)
    }
}
