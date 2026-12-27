//! Generic access to the values inside a value of the model, for searching and editing.
//! `#[derive(Bcf)]` implements [`Node`] for each type.

use std::any::Any;
use std::fmt;

use crate::rules::{Holds, Member};
use crate::{Data, DateTime, Number};

/// A type of the model: a [`Document`](crate::Document) or a part of one.
///
/// [`edit`](crate::edit) and [`find_all`](crate::find_all) find values of these types
/// inside each other. Only the types of this crate can implement the trait.
#[expect(private_bounds, reason = "this seals the trait")]
pub trait Part: Node {}

/// A value of the model and the values inside it.
pub(crate) trait Node: Any {
    /// The fields of a struct or the content of a choice, in the order of their
    /// declaration, each with its annotations.
    fn parts(&self) -> Vec<(&'static Member, &dyn Slot)> {
        Vec::new()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Slot> {
        Vec::new()
    }

    /// The content of a value that has no parts.
    fn leaf(&self) -> Option<Leaf<'_>> {
        None
    }

    /// Whether it says nothing: a blank text, or a type whose fields are all empty. A file
    /// contains no such values, because XML cannot tell them from missing ones.
    fn is_blank(&self) -> bool {
        match self.leaf() {
            Some(Leaf::Text(text)) => text.trim_ascii().is_empty(),
            Some(Leaf::Data(data)) => data.is_empty(),
            Some(_) => false,
            None => {
                let mut parts = self.parts().into_iter();
                parts.all(|(_, slot)| filled(slot).is_empty())
            }
        }
    }
}

/// The content of a value that has no parts.
#[derive(PartialEq, Eq, Hash)]
pub(crate) enum Leaf<'a> {
    Text(&'a str),
    Flag(bool),
    Integer(i32),
    Number(Number),
    DateTime(DateTime),
    Data(&'a Data),
}

impl Node for String {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::Text(self))
    }
}

impl Node for bool {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::Flag(*self))
    }
}

impl Node for i32 {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::Integer(*self))
    }
}

impl Node for Number {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::Number(*self))
    }
}

impl Node for DateTime {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::DateTime(*self))
    }
}

impl Node for Data {
    fn leaf(&self) -> Option<Leaf<'_>> {
        Some(Leaf::Data(self))
    }
}

/// The content of a field: one value or a container of values.
pub(crate) trait Slot {
    fn values(&self) -> Vec<&dyn Node>;

    fn values_mut(&mut self) -> Vec<&mut dyn Node>;

    /// Removes the values. A field that always has a value keeps it.
    fn clear(&mut self) {}
}

/// The values of a field that are not empty, with their indices.
pub(crate) fn filled(slot: &dyn Slot) -> Vec<(usize, &dyn Node)> {
    let values = slot.values().into_iter().enumerate();
    values.filter(|(_, value)| !value.is_blank()).collect()
}

/// The names of the fields that have a value.
pub(crate) fn present(node: &dyn Node) -> Vec<&'static str> {
    let parts = node.parts().into_iter();
    let parts = parts.filter(|(_, slot)| !filled(*slot).is_empty());
    parts.map(|(member, _)| member.name).collect()
}

/// How many values a field of this type holds.
pub(crate) trait Field {
    const HOLDS: Holds;
}

impl<T: Node> Field for T {
    const HOLDS: Holds = Holds::One;
}

impl<T: Node> Slot for T {
    fn values(&self) -> Vec<&dyn Node> {
        vec![self]
    }

    fn values_mut(&mut self) -> Vec<&mut dyn Node> {
        vec![self]
    }
}

impl<T: Node> Field for Option<T> {
    const HOLDS: Holds = Holds::One;
}

impl<T: Node> Slot for Option<T> {
    fn values(&self) -> Vec<&dyn Node> {
        self.iter().map(|value| value as &dyn Node).collect()
    }

    fn values_mut(&mut self) -> Vec<&mut dyn Node> {
        self.iter_mut().map(|it| it as &mut dyn Node).collect()
    }

    fn clear(&mut self) {
        *self = None;
    }
}

impl<T: Node> Field for Vec<T> {
    const HOLDS: Holds = Holds::Many;
}

impl<T: Node> Slot for Vec<T> {
    fn values(&self) -> Vec<&dyn Node> {
        self.iter().map(|value| value as &dyn Node).collect()
    }

    fn values_mut(&mut self) -> Vec<&mut dyn Node> {
        self.iter_mut().map(|it| it as &mut dyn Node).collect()
    }

    fn clear(&mut self) {
        self.clear();
    }
}

/// Changes every value of type `T` in a document or a part of one, at any depth.
///
/// This includes `within` itself.
///
/// # Examples
///
/// Closing the topics of one author, wherever they are:
///
/// ```
/// use bimrails_bcf::model::Topic;
/// use bimrails_bcf::{Document, edit};
///
/// fn close(document: &mut Document, author: &str) {
///     edit(document, |topic: &mut Topic| {
///         if topic.creation_author.as_deref() == Some(author) {
///             topic.topic_status = Some("Closed".to_owned());
///         }
///     });
/// }
/// ```
pub fn edit<T: Part>(within: &mut dyn Part, mut change: impl FnMut(&mut T)) {
    edit_in(within, &mut change);
}

fn edit_in<T: Part>(node: &mut dyn Node, change: &mut dyn FnMut(&mut T)) {
    for value in node.parts_mut().into_iter().flat_map(Slot::values_mut) {
        edit_in(value, change);
    }
    let node: &mut dyn Any = node;
    if let Some(value) = node.downcast_mut() {
        change(value);
    }
}

/// Returns all values of type `T` in a document or a part of one, at any depth.
///
/// This includes `within` itself.
#[must_use]
pub fn find_all<T: Part>(within: &dyn Part) -> Vec<&T> {
    find_in(within)
}

fn find_in<T: Part>(node: &dyn Node) -> Vec<&T> {
    let parts = node.parts().into_iter();
    let values = parts.flat_map(|(_, slot)| slot.values());
    let mut found: Vec<_> = values.flat_map(find_in).collect();
    let node: &dyn Any = node;
    found.extend(node.downcast_ref::<T>());
    found
}

/// The path from the document to a value, e.g. `topics[0].comments[1]`.
#[derive(Clone, Copy)]
pub(crate) enum Path<'a> {
    Document,
    Field(&'a Self, &'static str),
    /// One of several values of a field.
    Number(&'a Self, usize),
}

impl Path<'_> {
    /// The path of a field, or of the variant of a choice. Variants do not appear in paths.
    pub(crate) fn of_member(&self, member: &Member) -> Path<'_> {
        match member.holds {
            Holds::Variant => *self,
            _ => Path::Field(self, member.name),
        }
    }

    /// The path of one value of `member`, whose own path this is.
    pub(crate) fn of_value(&self, member: &Member, number: usize) -> Path<'_> {
        match member.holds {
            Holds::Many => Path::Number(self, number),
            _ => *self,
        }
    }
}

impl fmt::Display for Path<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document => Ok(()),
            Self::Field(Self::Document, name) => f.write_str(name),
            Self::Field(above, name) => write!(f, "{above}.{name}"),
            Self::Number(above, number) => write!(f, "{above}[{number}]"),
        }
    }
}
