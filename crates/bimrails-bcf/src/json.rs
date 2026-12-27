//! The JSON of the BCF API: reading and writing the parts of a document that it exchanges.
//!
//! JSON is read as a tree of elements like XML, so that both use the same tables and code.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Map, Value};

use crate::format::image_type;
use crate::node::{Leaf, Node, Part, filled};
use crate::rules::Holds;
use crate::xml::binding::{Binding, Form};
use crate::xml::read::Read;
use crate::xml::tree::Element;
use crate::{Data, Error};

/// A part of a document that the BCF API exchanges as JSON.
///
/// The JSON has the form of BCF API 3.0
/// (<https://github.com/buildingSMART/BCF-API/tree/release_3_0>). Each part is a resource of its
/// own there: the JSON of a [`Topic`](crate::model::Topic) contains neither its comments nor its
/// viewpoints, which have addresses of their own.
///
/// The library does not connect to a server. Only the types of this crate can implement the
/// trait.
///
/// # Examples
///
/// ```
/// use bimrails_bcf::model::Comment;
/// use bimrails_bcf::{Error, Resource};
///
/// fn main() -> Result<(), Error> {
///     let comment = Comment::from_json(r#"{"comment": "The wall is too thin."}"#)?;
///     assert_eq!(comment.comment.as_deref(), Some("The wall is too thin."));
///     assert_eq!(comment.to_json(), r#"{"comment":"The wall is too thin."}"#);
///     Ok(())
/// }
/// ```
#[expect(private_bounds, reason = "this seals the trait")]
pub trait Resource: Part + Read + Default {
    /// Writes the part as a JSON object.
    ///
    /// Fields without a value are left out, except for the lists of
    /// [`Extensions`](crate::model::Extensions). So are those that the API does not have in this
    /// object, e.g. the comments of a topic, which have an address of their own.
    ///
    /// The JSON can have fields that a certain request does not know, e.g. the `guid` of a new
    /// topic, and lacks those that only a server knows, e.g. the `topic_guid` of a comment.
    #[must_use]
    fn to_json(&self) -> String {
        Value::Object(write(self, Self::BINDINGS)).to_string()
    }

    /// Reads the part from a JSON object.
    ///
    /// Every field can be missing or `null`. Unknown fields are ignored.
    ///
    /// # Errors
    ///
    /// If the data is not JSON or no object, or if an image is not Base64.
    fn from_json(data: impl AsRef<[u8]>) -> Result<Self, Error> {
        let value: Value = serde_json::from_slice(data.as_ref())
            .map_err(|error| Error::new("JSON", error.to_string()))?;
        if !value.is_object() {
            return Err(Error::new("JSON", "not an object"));
        }
        let mut root = Element::default();
        read("", value, &mut root)?;
        let root = root.children.pop().unwrap_or_default();
        Ok(Self::read(&root, Form::Json).unwrap_or_default())
    }
}

/// The keys whose texts are images.
const IMAGES: [&str; 2] = ["snapshot_data", "bitmap_data"];
/// The end of these keys. The key with the type of the image ends with [`TYPE`] instead.
const DATA: &str = "_data";
const TYPE: &str = "_type";

/// Adds a value to `parent` as a child, or several children for a list.
fn read(key: &str, value: Value, parent: &mut Element) -> Result<(), Error> {
    let text = match value {
        Value::Null => return Ok(()),
        Value::Array(values) => {
            let mut values = values.into_iter();
            return values.try_for_each(|value| read(key, value, parent));
        }
        Value::Object(fields) => {
            let mut element = Element::new(key.to_owned());
            for (key, value) in fields {
                read(&key, value, &mut element)?;
            }
            parent.children.push(element);
            return Ok(());
        }
        Value::String(text) => text,
        value => value.to_string(),
    };
    let mut element = Element::with_text(key.to_owned(), text);
    if IMAGES.contains(&key) {
        let data = BASE64_STANDARD.decode(element.text.trim_ascii());
        let data = data.map_err(|error| Error::new(key, error.to_string()))?;
        element.data = Some(Data::from(data));
    }
    parent.children.push(element);
    Ok(())
}

/// The fields of a value, or the one of a choice.
fn write(node: &dyn Node, bindings: &[Binding]) -> Map<String, Value> {
    let mut object = Map::new();
    for (member, slot) in node.parts() {
        let mut own = bindings.iter();
        let Some(binding) = own.find(|it| it.member.name == member.name) else {
            continue;
        };
        let Some((last, above)) = binding.path(Form::Json).split_last() else {
            continue;
        };
        let values = filled(slot);
        if values.is_empty() && !binding.is_kept {
            continue;
        }
        let is_number = (member.format.first()).is_some_and(|(_, format)| format.is_number());
        let mut fields = Map::new();
        let mut written = Vec::new();
        for (_, value) in values {
            written.push(match value.leaf() {
                Some(Leaf::Text(text)) if is_number => number(text),
                Some(Leaf::Text(text)) => text.into(),
                Some(Leaf::Flag(flag)) => flag.into(),
                Some(Leaf::Data(data)) => {
                    if let (Some(key), Some(own)) = (last.strip_suffix(DATA), image_type(data)) {
                        fields.insert(format!("{key}{TYPE}"), own.into());
                    }
                    BASE64_STANDARD.encode(&**data).into()
                }
                None => write(value, binding.inner).into(),
            });
        }
        if member.holds == Holds::Many {
            fields.insert((*last).to_owned(), written.into());
        } else {
            for value in written {
                match value {
                    // The variant is a field of its own.
                    Value::Object(variant) if *last == "*" => fields.extend(variant),
                    value => _ = fields.insert((*last).to_owned(), value),
                }
            }
        }
        insert(&mut object, above, fields);
    }
    object
}

/// Adds fields to the object that the keys lead to, which is created if it is missing.
fn insert(object: &mut Map<String, Value>, keys: &[&str], fields: Map<String, Value>) {
    let [key, below @ ..] = keys else {
        return object.extend(fields);
    };
    let mut inner = match object.remove(*key) {
        Some(Value::Object(inner)) => inner,
        _ => Map::new(),
    };
    insert(&mut inner, below, fields);
    object.insert((*key).to_owned(), inner.into());
}

/// The number in a text, or the text if it is none.
fn number(text: &str) -> Value {
    let text = text.trim();
    if let Ok(number) = text.parse::<i64>() {
        return number.into();
    }
    let number = text.parse::<f64>().ok();
    let number = number.and_then(serde_json::Number::from_f64);
    number.map_or_else(|| text.into(), Value::from)
}
