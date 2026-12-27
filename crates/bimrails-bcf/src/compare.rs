//! What is different between two documents.

use std::collections::HashMap;
use std::fmt;

use crate::format::Format;
use crate::model::Document;
use crate::node::{Leaf, Node, Path, Slot, filled};
use crate::rules::{Holds, Member};

/// A difference between two documents.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Difference {
    /// The path of the field or part, e.g. `topics[0].comments[1]`. Indices start at 0. What was
    /// removed has its path in the old document, and everything else that in the new one.
    pub path: String,
    /// The GUID of the topic, comment or other part that this is, or that contains the field.
    pub guid: Option<String>,
    /// Whether the value was added, removed or changed.
    pub kind: DifferenceKind,
    /// The old text, number, date or truth value as text. It is missing for the content of files
    /// and for parts with fields of their own.
    pub old: Option<String>,
    /// The new one.
    pub new: Option<String>,
}

/// The kinds of a [`Difference`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DifferenceKind {
    /// Only the new document has the value.
    Added,
    /// Only the old document has the value.
    Removed,
    /// Both documents have a value, but not the same.
    Changed,
}

impl DifferenceKind {
    /// Returns the name of the kind, e.g. `added`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
        }
    }
}

impl fmt::Display for DifferenceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Writes the difference for a person, e.g.
/// ``topics[0].topic_status: changed from `Open` to `Closed` ``.
impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.kind)?;
        match (&self.old, &self.new) {
            (Some(old), Some(new)) => write!(f, " from `{old}` to `{new}`"),
            (Some(value), None) | (None, Some(value)) => write!(f, " `{value}`"),
            (None, None) => Ok(()),
        }
    }
}

impl Document {
    /// Returns what is different in a newer document.
    ///
    /// Topics and other parts with a GUID are compared with the part that has the same GUID, and
    /// files with the one that has the same path, apart from upper and lower case. In all other
    /// lists, a value is either the same or it was added or removed. The order of a list does not count, and neither does the time
    /// zone in which a date is written.
    ///
    /// If the documents have different versions, [`convert`](Self::convert) one of them first.
    /// Otherwise, values that only one of the versions has are reported too.
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::Document;
    /// use bimrails_bcf::model::{Topic, Version};
    ///
    /// let mut old = Document::new(Version::V3_0);
    /// old.topics.push(Topic {
    ///     guid: Some("0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11".to_owned()),
    ///     topic_status: Some("Open".to_owned()),
    ///     ..Topic::default()
    /// });
    /// let mut new = old.clone();
    /// new.topics[0].topic_status = Some("Closed".to_owned());
    /// assert_eq!(
    ///     old.compare(&new)[0].to_string(),
    ///     "topics[0].topic_status: changed from `Open` to `Closed`",
    /// );
    /// ```
    #[must_use]
    pub fn compare(&self, new: &Self) -> Vec<Difference> {
        let mut differences = Vec::new();
        let place = Place {
            old: &Path::Document,
            new: &Path::Document,
            guid: None,
        };
        compare(self, new, &place, &mut differences);
        differences
    }
}

/// Where two values are.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub(crate) old: &'a Path<'a>,
    pub(crate) new: &'a Path<'a>,
    /// The GUID of the part around them.
    pub(crate) guid: Option<&'a str>,
}

impl Place<'_> {
    /// What is different at this place, if only one of the documents or both have a value.
    fn difference(&self, old: Option<&dyn Node>, new: Option<&dyn Node>) -> Difference {
        let (kind, path) = match (old, new) {
            (None, _) => (DifferenceKind::Added, self.new),
            (_, None) => (DifferenceKind::Removed, self.old),
            _ => (DifferenceKind::Changed, self.new),
        };
        let own = old.or(new).and_then(guid);
        Difference {
            path: path.to_string(),
            guid: own.or(self.guid).map(str::to_owned),
            kind,
            old: old.and_then(text),
            new: new.and_then(text),
        }
    }
}

/// Adds the differences between two values of the same type.
pub(crate) fn compare(
    old: &dyn Node,
    new: &dyn Node,
    place: &Place<'_>,
    differences: &mut Vec<Difference>,
) {
    if old.leaf().is_some() {
        if Content::of(old) != Content::of(new) {
            differences.push(place.difference(Some(old), Some(new)));
        }
        return;
    }
    let guid = guid(old).or(place.guid);
    for ((member, old), (other, new)) in old.parts().into_iter().zip(new.parts()) {
        let place = &Place {
            old: &place.old.of_member(member),
            new: &place.new.of_member(member),
            guid,
        };
        if member.name != other.name {
            // Another variant of a choice.
            differences.push(place.difference(first(old), first(new)));
        } else if member.holds == Holds::Many {
            compare_lists(old, new, member, place, differences);
        } else {
            match (first(old), first(new)) {
                (None, None) => {}
                (Some(old), Some(new)) => compare(old, new, place, differences),
                (old, new) => differences.push(place.difference(old, new)),
            }
        }
    }
}

fn compare_lists(
    old: &dyn Slot,
    new: &dyn Slot,
    member: &Member,
    place: &Place<'_>,
    differences: &mut Vec<Difference>,
) {
    let (old, new) = (filled(old), filled(new));
    let mut removed: Vec<_> = old.iter().map(Some).collect();
    let partners = partners(old.iter().map(|it| it.1), new.iter().map(|it| it.1));
    for ((number, value), found) in new.iter().zip(partners) {
        let before = found.and_then(|at| removed[at].take());
        let place = &Place {
            old: &place.old.of_value(member, before.map_or(0, |it| it.0)),
            new: &place.new.of_value(member, *number),
            guid: place.guid,
        };
        match before {
            Some((_, before)) => compare(*before, *value, place, differences),
            None => differences.push(place.difference(None, Some(*value))),
        }
    }
    for (number, value) in removed.into_iter().flatten() {
        let place = &Place {
            old: &place.old.of_value(member, *number),
            ..*place
        };
        differences.push(place.difference(Some(*value), None));
    }
}

/// For each value of `new`, the index of the value of `old` that belongs to it. No index occurs
/// twice.
pub(crate) fn partners<'a>(
    old: impl Iterator<Item = &'a dyn Node>,
    new: impl Iterator<Item = &'a dyn Node>,
) -> Vec<Option<usize>> {
    let mut groups: HashMap<_, [Vec<_>; 2]> = HashMap::new();
    for (number, value) in old.enumerate() {
        groups.entry(Key::of(value)).or_default()[0].push((number, value));
    }
    let mut count = 0;
    for (number, value) in new.enumerate() {
        groups.entry(Key::of(value)).or_default()[1].push((number, value));
        count += 1;
    }
    let mut partners = vec![None; count];
    for [mut old, mut new] in groups.into_values() {
        if old.len() > 1 || new.len() > 1 {
            // Several parts have the same GUID, so those with the same content come first.
            let mut same: HashMap<_, Vec<_>> = HashMap::new();
            for (number, value) in old.iter().rev() {
                same.entry(Content::of(*value)).or_default().push(*number);
            }
            new.retain(|(number, value)| {
                let found = same.get_mut(&Content::of(*value)).and_then(Vec::pop);
                partners[*number] = found;
                found.is_none()
            });
            let mut left: Vec<_> = same.into_values().flatten().collect();
            left.sort_unstable();
            old.retain(|(number, _)| left.binary_search(number).is_ok());
        }
        for ((before, _), (after, _)) in old.into_iter().zip(new) {
            partners[after] = Some(before);
        }
    }
    partners
}

/// By what a value of a list is recognised.
#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Guid(String),
    /// In lower case, because upper and lower case do not matter on many computers.
    Path(String),
    Content(Content<'a>),
}

impl<'a> Key<'a> {
    fn of(value: &'a dyn Node) -> Self {
        if let Some(guid) = guid(value) {
            return Self::Guid(Format::Guid.tidy(guid));
        }
        if let Some(path) = field(value, "path") {
            return Self::Path(path.trim().to_lowercase());
        }
        Self::Content(Content::of(value))
    }
}

/// Everything that a value says.
#[derive(PartialEq, Eq, Hash)]
enum Content<'a> {
    Leaf(Leaf<'a>),
    /// The same moment can be written in several time zones.
    Moment(i128),
    Parts(Vec<(&'static str, Vec<Self>)>),
}

impl<'a> Content<'a> {
    fn of(node: &'a dyn Node) -> Self {
        match node.leaf() {
            Some(Leaf::DateTime(date)) => return Self::Moment(date.timestamp_nanos()),
            Some(leaf) => return Self::Leaf(leaf),
            None => {}
        }
        let parts = node.parts().into_iter().map(|(member, slot)| {
            let values = filled(slot).into_iter();
            (member.name, values.map(|(_, it)| Self::of(it)).collect())
        });
        Self::Parts(parts.collect())
    }
}

/// The GUID of a part, if it has one.
pub(crate) fn guid(node: &dyn Node) -> Option<&str> {
    field(node, "guid")
}

/// The text of a field.
fn field<'a>(node: &'a dyn Node, name: &str) -> Option<&'a str> {
    let mut parts = node.parts().into_iter();
    let (_, slot) = parts.find(|(member, _)| member.name == name)?;
    match first(slot)?.leaf() {
        Some(Leaf::Text(text)) => Some(text),
        _ => None,
    }
}

/// The value of a field that has at most one.
fn first(slot: &dyn Slot) -> Option<&dyn Node> {
    filled(slot).first().map(|(_, value)| *value)
}

fn text(node: &dyn Node) -> Option<String> {
    match node.leaf()? {
        Leaf::Text(text) => Some(text.to_owned()),
        Leaf::Flag(flag) => Some(flag.to_string()),
        Leaf::Integer(number) => Some(number.to_string()),
        Leaf::Number(number) => Some(number.to_string()),
        Leaf::DateTime(date) => Some(date.to_string()),
        Leaf::Data(_) => None,
    }
}
