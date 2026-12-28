//! The rules in the `bcf` annotations: which fields a version allows or requires, and the
//! conditions under which a rule applies.

use crate::Version;
use crate::format::{Format, Range};

/// What conditions are checked against: the place of a value in the document.
#[derive(Clone, Copy)]
pub(crate) struct Cx<'a> {
    pub(crate) version: Version,
    /// The names of the fields of the struct that have a value.
    pub(crate) fields: &'a [&'static str],
}

impl Cx<'_> {
    /// For rules that only depend on the version.
    pub(crate) fn of(version: Version) -> Self {
        Self {
            version,
            fields: &[],
        }
    }
}

/// A condition. It holds if one of its clauses does.
pub(crate) type Cond = &'static [Clause];

/// Tests that must all pass. Without any, the clause always holds.
pub(crate) struct Clause {
    pub(crate) version: Option<Version>,
    /// Fields of the same struct that must have a value.
    pub(crate) present: &'static [&'static str],
    /// Fields of the same struct that must not have a value.
    pub(crate) absent: &'static [&'static str],
}

impl Clause {
    pub(crate) fn holds(&self, cx: &Cx<'_>) -> bool {
        self.version.is_none_or(|version| version == cx.version)
            && self.present.iter().all(|field| cx.fields.contains(field))
            && !self.absent.iter().any(|field| cx.fields.contains(field))
    }
}

/// The clause that makes the condition hold, if there is one.
pub(crate) fn holds(cond: Cond, cx: &Cx<'_>) -> Option<&'static Clause> {
    cond.iter().find(|clause| clause.holds(cx))
}

/// Values with conditions. The first one whose condition holds applies.
pub(crate) type Valued<T> = &'static [(Clause, T)];

pub(crate) fn value<T: Copy>(rule: Valued<T>, cx: &Cx<'_>) -> Option<T> {
    let mut rule = rule.iter();
    rule.find(|(clause, _)| clause.holds(cx)).map(|(_, v)| *v)
}

/// What the annotations say about a field, or about a variant of a choice.
pub(crate) struct Member {
    pub(crate) name: &'static str,
    pub(crate) holds: Holds,
    pub(crate) forbidden: Cond,
    pub(crate) required: Cond,
    /// Where an empty element is written if there is no value.
    pub(crate) blank: Cond,
    pub(crate) format: Valued<Format>,
    pub(crate) range: Valued<Range>,
}

/// How many values a member holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    /// A field with at most one value.
    One,
    /// A field with several values.
    Many,
    Variant,
}
