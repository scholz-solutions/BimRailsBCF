use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

use crate::Error;

/// A number, e.g. a coordinate in metres. It is an [`f64`], as the schemas of BCF define it.
///
/// Unlike an `f64`, it can be compared and sorted in every case: `NaN` equals itself and comes
/// last.
///
/// # Examples
///
/// ```
/// use bimrails_bcf::Number;
///
/// let height = Number::from(2.5);
/// assert_eq!(height.get() * 2.0, 5.0);
/// assert_eq!("2.50".parse(), Ok(height));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Number(f64);

impl Number {
    /// Returns the number as an `f64`.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Number {}

impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Number {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Hash for Number {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl From<f64> for Number {
    fn from(number: f64) -> Self {
        // Numbers that mean the same have the same bits, so that they are equal and have the same
        // text. The sum turns `-0.0` into `0.0`.
        Self(if number.is_nan() {
            f64::NAN
        } else {
            number + 0.0
        })
    }
}

impl From<i32> for Number {
    fn from(number: i32) -> Self {
        Self(number.into())
    }
}

impl From<Number> for f64 {
    fn from(number: Number) -> Self {
        number.0
    }
}

impl FromStr for Number {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let number = text.trim_ascii().parse::<f64>().map(Self::from);
        number.map_err(|_| Error::new(format!("`{text}`"), "must be a number such as 12.5"))
    }
}

/// Writes the shortest text that stands for exactly this number, e.g. `12.5`, `60` or `1e-7`.
/// With a width or precision, it has the form of an `f64`.
impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.width().is_some() || f.precision().is_some() {
            return fmt::Display::fmt(&self.0, f);
        }
        // `Display` of `f64` writes `1e300` with all its zeros.
        let text = format!("{:?}", self.0);
        f.write_str(text.strip_suffix(".0").unwrap_or(&text))
    }
}
