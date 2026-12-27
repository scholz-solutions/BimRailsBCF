//! How a text has to look, by the schemas and the documentation of BCF.

/// The form of a text, from the annotation `format`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Guid,
    IfcGuid,
    DateTime,
    Integer,
    Number,
    /// A number greater than 0.
    Positive,
    /// The angle of a camera in degrees.
    Angle,
    /// The same with the limits of BCF 2.1.
    NarrowAngle,
    Color,
    /// The same with the limits of BCF 2.1.
    UpperColor,
    FileName,
    Path,
}

impl Format {
    pub(crate) fn fits(self, text: &str) -> bool {
        let number = || text.parse::<f64>().ok().filter(|_| is_number(text));
        match self {
            Self::Guid => is_guid(text),
            Self::IfcGuid => {
                let is_right = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
                text.len() == 22 && text.bytes().all(is_right)
            }
            Self::DateTime => {
                let parts = without_zone(text).split_once('T');
                parts.is_some_and(|(date, time)| is_date(date) && is_time(time))
            }
            Self::Integer => text.parse::<i32>().is_ok(),
            Self::Number => number().is_some_and(f64::is_finite),
            Self::Positive => number().is_some_and(|it| it > 0.0 && it.is_finite()),
            Self::Angle => number().is_some_and(|it| it > 0.0 && it < 180.0),
            Self::NarrowAngle => number().is_some_and(|it| (45.0..=60.0).contains(&it)),
            Self::Color => is_color(text),
            Self::UpperColor => is_color(text) && !text.contains(char::is_lowercase),
            Self::FileName => is_name(text),
            Self::Path => text.split('/').all(is_name),
        }
    }

    /// The text in the form that BCF asks for, if there is only one meaning that it can have.
    /// Any other text stays as it is.
    pub(crate) fn tidy(self, text: &str) -> String {
        let text = text.trim();
        let tidy = match self {
            Self::Guid => tidy_guid(text),
            Self::DateTime => tidy_date_time(text),
            Self::Integer => match text.split_once('.') {
                Some((number, fraction)) if fraction.bytes().all(|c| c == b'0') => {
                    number.to_owned()
                }
                _ => return text.to_owned(),
            },
            Self::Color | Self::UpperColor => text.trim_start_matches('#').to_uppercase(),
            _ => return text.to_owned(),
        };
        if self.fits(&tidy) {
            tidy
        } else {
            text.to_owned()
        }
    }

    pub(crate) const fn is_number(self) -> bool {
        matches!(
            self,
            Self::Integer | Self::Number | Self::Positive | Self::Angle | Self::NarrowAngle
        )
    }

    /// What the text should have been.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Guid => "a GUID such as 0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11",
            Self::IfcGuid => "an IFC GUID with 22 characters such as 2O2Fr$t4X7Zf8NOew3FNr2",
            Self::DateTime => "a date and time such as 2026-12-31T09:30:00Z",
            Self::Integer => "an integer such as 12",
            Self::Number => "a number such as 12.5 or 1.5E3",
            Self::Positive => "a number greater than 0 such as 1.5",
            Self::Angle => "a number of degrees between 0 and 180 such as 60",
            Self::NarrowAngle => "a number of degrees from 45 to 60, the limits of BCF 2.1",
            Self::Color => "a color such as FF0000, or 80FF0000 with transparency",
            Self::UpperColor => "a color in upper case such as FF0000",
            Self::FileName => "a file name without `/` or `:`",
            Self::Path => "a path such as plans/ground-floor.pdf",
        }
    }
}

/// The type of an image by its first bytes, which is also the extension of its file name. BCF
/// allows only these two.
pub(crate) fn image_type(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else {
        None
    }
}

pub(crate) fn is_guid(text: &str) -> bool {
    let mut parts = text.split('-');
    let is_hex = |c: u8| c.is_ascii_digit() || matches!(c, b'a'..=b'f');
    let is_part = |length: usize| {
        let part = parts.next();
        part.is_some_and(|it| it.len() == length && it.bytes().all(is_hex))
    };
    [8, 4, 4, 4, 12].into_iter().all(is_part) && parts.next().is_none()
}

/// A GUID in lower case and with hyphens, without the braces that some programs write.
fn tidy_guid(text: &str) -> String {
    let text = text.trim_start_matches('{').trim_end_matches('}');
    let digits = text.to_lowercase();
    if digits.len() != 32 || !digits.is_ascii() {
        return digits;
    }
    let parts = [0..8, 8..12, 12..16, 16..20, 20..32].map(|range| &digits[range]);
    parts.join("-")
}

/// A date and time with a `T`, with seconds and with a colon in the time zone, which the
/// documentation of BCF leaves out in `+0200`.
fn tidy_date_time(text: &str) -> String {
    let mut text = text.replacen(' ', "T", 1);
    if let Some((start, zone)) = text.split_at_checked(text.len().saturating_sub(4))
        && start.ends_with(['+', '-'])
        && start.contains('T')
        && is_digits(zone)
    {
        text = format!("{start}{}:{}", &zone[..2], &zone[2..]);
    }
    let own = without_zone(&text);
    if own.split_once('T').is_some_and(|(_, time)| time.len() == 5) {
        text = format!("{own}:00{}", &text[own.len()..]);
    }
    text
}

fn is_color(text: &str) -> bool {
    matches!(text.len(), 6 | 8) && text.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Whether the text can be the name of a file or folder in an archive. A colon is part of a drive
/// such as `C:` on Windows.
fn is_name(text: &str) -> bool {
    let is_wrong = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':');
    !text.trim().is_empty() && !matches!(text, "." | "..") && !text.contains(is_wrong)
}

fn is_number(text: &str) -> bool {
    let (number, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    is_decimal(number) && is_digits(exponent)
}

/// What is wrong if the text has a character that XML does not allow, even escaped.
pub(crate) fn wrong_char(text: &str) -> Option<String> {
    let is_right = |c| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..);
    let wrong = text.chars().find(|c| !is_right(*c))?;
    Some(format!("XML cannot contain the character {wrong:?}"))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit())
}

fn is_decimal(text: &str) -> bool {
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    is_digits(&text.replacen('.', "", 1))
}

/// The text without the time zone at its end, `Z` or for example `+01:00`.
fn without_zone(text: &str) -> &str {
    let is_zone = |zone: &str| {
        let (hours, minutes) = zone.split_once(':')?;
        let (hours, minutes) = (two_digits(hours)?, two_digits(minutes)?);
        Some(minutes < 60 && hours * 60 + minutes <= 14 * 60)
    };
    if let Some(rest) = text.strip_suffix('Z') {
        return rest;
    }
    match text.rsplit_once(['+', '-']) {
        Some((rest, zone)) if is_zone(zone) == Some(true) => rest,
        _ => text,
    }
}

fn two_digits(text: &str) -> Option<u32> {
    let is_right = text.len() == 2 && is_digits(text);
    is_right.then(|| text.parse().ok())?
}

fn is_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let year = parts
        .next()
        .filter(|year| year.len() == 4 && is_digits(year));
    let year = year
        .and_then(|year| year.parse::<u32>().ok())
        .unwrap_or_default();
    let month = parts.next().and_then(two_digits);
    let day = parts.next().and_then(two_digits);
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        Some(2) if is_leap => 29,
        Some(2) => 28,
        Some(4 | 6 | 9 | 11) => 30,
        Some(1..=12) => 31,
        _ => 0,
    };
    year > 0 && day.is_some_and(|day| (1..=days).contains(&day)) && parts.next().is_none()
}

fn is_time(text: &str) -> bool {
    let (time, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let mut parts = time.split(':').map(two_digits);
    let parts = (
        parts.next().flatten(),
        parts.next().flatten(),
        parts.next().flatten(),
        parts.next(),
    );
    let is_right = match parts {
        (Some(24), Some(0), Some(0), None) => fraction.bytes().all(|c| c == b'0'),
        (Some(0..24), Some(0..60), Some(0..60), None) => true,
        _ => false,
    };
    is_right && is_digits(fraction)
}
