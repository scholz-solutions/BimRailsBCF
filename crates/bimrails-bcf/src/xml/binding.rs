use super::tree::Element;
use crate::rules::{Cx, Member, Valued, value};
use crate::{Data, DateTime, Number, Version};

/// Where the values of a field, or of a variant of a choice, are located.
pub(crate) struct Binding {
    pub(crate) member: &'static Member,
    /// Names of the elements that lead to the values, which can depend on the version. The last
    /// one can also be:
    ///
    /// - `@` and the name of an attribute
    /// - `.` for the element itself
    /// - `*` for its children, named by the variants
    pub(crate) path: Valued<Path>,
    /// The same for the keys in the JSON of the BCF API. It is empty if the API does not have
    /// the field.
    pub(crate) json: Path,
    /// An empty list is written to JSON.
    pub(crate) is_kept: bool,
    /// [`Bindings::BINDINGS`] of the type of the value.
    pub(crate) inner: &'static [Self],
}

type Path = &'static [&'static str];

/// The locations of the parts of a type, for reading and writing.
pub(crate) trait Bindings {
    /// The fields of a struct or the variants of a choice.
    const BINDINGS: &'static [Binding] = &[];
}

impl Bindings for String {}

impl Bindings for bool {}

impl Bindings for i32 {}

impl Bindings for Number {}

impl Bindings for DateTime {}

impl Bindings for Data {}

/// The form of a tree of elements.
#[derive(Clone, Copy)]
pub(crate) enum Form {
    Xml(Version),
    Json,
}

impl Binding {
    pub(crate) fn path(&self, form: Form) -> Path {
        match form {
            Form::Xml(version) => value(self.path, &Cx::of(version)).unwrap_or_default(),
            Form::Json => self.json,
        }
    }

    /// The paths to try one after another. Some programs write a file in the form of another
    /// version than the one that it states.
    pub(crate) fn places(&self, form: Form) -> Vec<Path> {
        let own = self.path(form);
        let mut places = vec![own];
        if let Form::Xml(_) = form {
            let all = self.path.iter().map(|(_, path)| *path);
            places.extend(all.filter(|path| *path != own));
        }
        places
    }
}

/// The index of the variant that the element stands for.
pub(crate) fn variant(variants: &[Binding], element: &Element, form: Form) -> Option<usize> {
    let mut variants = variants.iter();
    variants.position(|variant| matches!(variant.path(form), [name] if element.is(name)))
}
