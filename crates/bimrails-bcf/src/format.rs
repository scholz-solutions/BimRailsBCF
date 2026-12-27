//! How a text has to look and which numbers are allowed, by the schemas and the documentation of
//! BCF.

/// The form of a text, from the annotation `format`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Guid,
    IfcGuid,
    Color,
    /// The same with the limits of BCF 2.1.
    UpperColor,
    FileName,
    Path,
}

impl Format {
    pub(crate) fn fits(self, text: &str) -> bool {
        match self {
            Self::Guid => is_guid(text),
            Self::IfcGuid => {
                let is_right = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
                text.len() == 22 && text.bytes().all(is_right)
            }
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
            Self::Color | Self::UpperColor => text.trim_start_matches('#').to_uppercase(),
            _ => return text.to_owned(),
        };
        if self.fits(&tidy) {
            tidy
        } else {
            text.to_owned()
        }
    }

    /// What the text should have been.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Guid => "a GUID such as 0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11",
            Self::IfcGuid => "an IFC GUID with 22 characters such as 2O2Fr$t4X7Zf8NOew3FNr2",
            Self::Color => "a color such as FF0000, or 80FF0000 with transparency",
            Self::UpperColor => "a color in upper case such as FF0000",
            Self::FileName => "a file name without `/` or `:`",
            Self::Path => "a path such as plans/ground-floor.pdf",
        }
    }
}

/// The numbers that are allowed, from the annotation `range`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Range {
    /// A number greater than 0.
    Positive,
    /// The angle of a camera in degrees.
    Angle,
    /// The same with the limits of BCF 2.1.
    NarrowAngle,
}

impl Range {
    pub(crate) fn contains(self, number: f64) -> bool {
        match self {
            Self::Positive => number > 0.0,
            Self::Angle => number > 0.0 && number < 180.0,
            Self::NarrowAngle => (45.0..=60.0).contains(&number),
        }
    }

    /// What the number should have been.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Positive => "greater than 0",
            Self::Angle => "between 0 and 180 degrees",
            Self::NarrowAngle => "from 45 to 60 degrees, the limits of BCF 2.1",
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

fn is_color(text: &str) -> bool {
    matches!(text.len(), 6 | 8) && text.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Whether the text can be the name of a file or folder in an archive. A colon is part of a drive
/// such as `C:` on Windows.
fn is_name(text: &str) -> bool {
    let is_wrong = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':');
    !text.trim().is_empty() && !matches!(text, "." | "..") && !text.contains(is_wrong)
}

/// What is wrong if the text has a character that XML does not allow, even escaped.
pub(crate) fn wrong_char(text: &str) -> Option<String> {
    let is_right = |c| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..);
    let wrong = text.chars().find(|c| !is_right(*c))?;
    Some(format!("XML cannot contain the character {wrong:?}"))
}
