use super::binding::{Binding, Bindings, Form, variant};
use super::tree::Element;
use crate::rules::{self, Cx};
use crate::{Data, DateTime, Number, Version};

/// A type that can be read from an element or attribute.
pub(crate) trait Read: Bindings + Sized {
    /// Returns none if the element contains nothing that the type can hold.
    fn read(element: &Element, form: Form) -> Option<Self>;
}

/// The type of a field: one value or a container of values.
pub(crate) trait ReadField: Sized {
    type Value: Read;

    fn read_field(binding: &Binding, element: &Element, form: Form) -> Self;
}

impl<T: Read + Default> ReadField for T {
    type Value = T;

    fn read_field(binding: &Binding, element: &Element, form: Form) -> Self {
        Option::read_field(binding, element, form).unwrap_or_default()
    }
}

impl<T: Read> ReadField for Option<T> {
    type Value = T;

    fn read_field(binding: &Binding, element: &Element, form: Form) -> Self {
        read_values(binding, element, form, 1).pop()
    }
}

impl<T: Read> ReadField for Vec<T> {
    type Value = T;

    fn read_field(binding: &Binding, element: &Element, form: Form) -> Self {
        read_values(binding, element, form, usize::MAX)
    }
}

/// Reads up to `most` values in the first place that has any.
fn read_values<T: Read>(binding: &Binding, element: &Element, form: Form, most: usize) -> Vec<T> {
    let places = binding.places(form).into_iter();
    let mut values = places.map(|path| {
        let mut found = Vec::new();
        find(path, element, &mut |it| found.push(it));
        let choice = |it: &&Element| path != ["*"] || variant(binding.inner, it, form).is_some();
        let values = found.into_iter().filter(choice);
        let values = values.filter_map(|it| read_value(binding, it, form));
        values.take(most).collect::<Vec<T>>()
    });
    values.find(|values| !values.is_empty()).unwrap_or_default()
}

/// Calls `each` for the elements that a path leads to.
fn find<'e>(path: &[&str], element: &'e Element, each: &mut dyn FnMut(&'e Element)) {
    match path {
        [] => {}
        ["."] => each(element),
        ["*"] => element.children.iter().for_each(each),
        [name] => element
            .children
            .iter()
            .filter(|it| it.is(name))
            .for_each(each),
        [name, below @ ..] => {
            for child in element.children.iter().filter(|it| it.is(name)) {
                find(below, child, each);
            }
        }
    }
}

fn read_value<T: Read>(binding: &Binding, element: &Element, form: Form) -> Option<T> {
    let cx = &Cx {
        version: match form {
            Form::Xml(version) => version,
            // The API is that of BCF 3.0.
            Form::Json => Version::V3_0,
        },
        fields: &[],
    };
    let Some(format) = rules::value(binding.member.format, cx) else {
        return T::read(element, form);
    };
    T::read(&Element::with_text("", format.tidy(&element.text)), form)
}

impl Read for String {
    fn read(element: &Element, _: Form) -> Option<Self> {
        let text = &element.text;
        (!text.trim_ascii().is_empty()).then(|| text.clone())
    }
}

impl Read for bool {
    fn read(element: &Element, _: Form) -> Option<Self> {
        match element.text.trim_ascii().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }
}

impl Read for i32 {
    fn read(element: &Element, _: Form) -> Option<Self> {
        let text = element.text.trim_ascii();
        // Some programs write `1.0`.
        let (number, fraction) = text.split_once('.').unwrap_or((text, ""));
        let is_whole = fraction.bytes().all(|it| it == b'0');
        number.parse().ok().filter(|_| is_whole)
    }
}

impl Read for Number {
    fn read(element: &Element, _: Form) -> Option<Self> {
        element.text.parse().ok()
    }
}

impl Read for DateTime {
    fn read(element: &Element, _: Form) -> Option<Self> {
        element.text.parse().ok()
    }
}

impl Read for Data {
    fn read(element: &Element, _: Form) -> Option<Self> {
        element.data.clone().filter(|data| !data.is_empty())
    }
}
