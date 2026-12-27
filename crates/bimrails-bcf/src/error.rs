use std::fmt;

/// An error while reading or writing. Its text names the place and the problem,
/// e.g. `topics[0].title: missing`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The path of a field, the name of a file in the archive, with the line if it is known, or
    /// the text that cannot be read.
    place: String,
    reason: String,
}

impl Error {
    pub(crate) fn new(place: impl Into<String>, reason: impl Into<String>) -> Self {
        let (place, reason) = (place.into(), reason.into());
        Self { place, reason }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.reason)
    }
}

impl std::error::Error for Error {}
