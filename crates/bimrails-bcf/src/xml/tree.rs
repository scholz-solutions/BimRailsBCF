//! XML as a tree of elements: parsing it, and writing it as Canonical XML 1.0.

use std::borrow::Cow;
use std::error::Error as _;

use quick_xml::encoding::{self, DetectedEncoding, detect_encoding};
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::{Data, Error};

/// How deep elements may be nested. Real files stay far below this. The limit turns a broken
/// file into an error instead of a stack overflow.
const MAX_DEPTH: usize = 64;

/// An element, or an attribute, which is stored as a child whose name starts with `@`.
///
/// BCF has no namespaces, so names have no prefix here. Declarations of namespaces and the
/// attributes of XML Schema are left out.
#[derive(Clone, Default)]
pub(crate) struct Element {
    pub(crate) name: Cow<'static, str>,
    /// All text directly in the element.
    pub(crate) text: String,
    pub(crate) children: Vec<Self>,
    /// The content of the file that the text names. It is not part of the XML.
    pub(crate) data: Option<Data>,
}

impl Element {
    pub(crate) fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// An attribute, or any element with only a text.
    pub(crate) fn with_text(name: impl Into<Cow<'static, str>>, text: String) -> Self {
        Self {
            text,
            ..Self::new(name)
        }
    }

    pub(crate) fn with_data(name: impl Into<Cow<'static, str>>, data: Data) -> Self {
        Self {
            data: Some(data),
            ..Self::new(name)
        }
    }

    pub(crate) fn with_children(
        name: impl Into<Cow<'static, str>>,
        children: impl IntoIterator<Item = Self>,
    ) -> Self {
        Self {
            children: children.into_iter().collect(),
            ..Self::new(name)
        }
    }

    /// Whether the element has this name. Upper and lower case do not matter, because programs
    /// confuse them, e.g. in `isExternal` and `IsExternal`. They also confuse attributes and
    /// elements, and BCF has no names that are both in the same element.
    pub(crate) fn is(&self, name: &str) -> bool {
        let own = self.name.trim_start_matches('@');
        own.eq_ignore_ascii_case(name.trim_start_matches('@'))
    }

    /// The first child with the name.
    pub(crate) fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|it| it.is(name))
    }

    pub(crate) fn child_mut(&mut self, name: &str) -> Option<&mut Self> {
        self.children.iter_mut().find(|it| it.is(name))
    }

    /// The text of the first child with the name, without white space around it. Returns none if
    /// it is blank.
    pub(crate) fn text_of(&self, name: &str) -> Option<&str> {
        let text = self.child(name)?.text.trim_ascii();
        (!text.is_empty()).then_some(text)
    }

    /// Removes all children with the name and returns the first one.
    pub(crate) fn take(&mut self, name: &str) -> Option<Self> {
        let mut found = self.children.extract_if(.., |it| it.is(name));
        let first = found.next();
        found.for_each(drop);
        first
    }

    /// The text as a truth value. Some programs write it in upper case.
    pub(crate) fn flag(&self) -> Option<bool> {
        match self.text.trim_ascii().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }

    fn is_attribute(&self) -> bool {
        self.name.starts_with('@')
    }

    /// Follows `names` downwards and returns the last element. On each level, the first child
    /// with the name is used, or else a new one is added.
    pub(crate) fn descend(&mut self, names: &[&'static str]) -> &mut Self {
        names.iter().fold(self, |element, name| {
            let found = element.children.iter().position(|it| it.is(name));
            let at = found.unwrap_or_else(|| {
                element.children.push(Self::new(*name));
                element.children.len() - 1
            });
            &mut element.children[at]
        })
    }
}

/// Parses the file called `name` into its root element.
///
/// Most errors are those of `quick-xml`. The others are about what it does not check, but a tree
/// needs: a limited size and depth, and one root element, whose end tag is not missing.
///
/// `left` is how many elements and attributes the file may have. It is reduced by those that it
/// has.
pub(crate) fn parse(name: &str, data: &[u8], left: &mut usize) -> Result<Element, Error> {
    let text = decode(name, data)?;
    let mut reader = Reader::from_str(&text);
    let config = reader.config_mut();
    config.expand_empty_elements = true;
    config.allow_dangling_amp = true;
    // The first entry is an artificial parent of the root element.
    let mut open = vec![Element::default()];
    loop {
        let event = reader.read_event();
        let event =
            event.map_err(|it| error_at(name, &text, reader.error_position(), reason(&it)))?;
        let depth = open.len();
        let Some(current) = open.last_mut() else {
            break;
        };
        match event {
            Event::Start(tag) => {
                if depth > MAX_DEPTH {
                    let reason = format!("elements nested deeper than {MAX_DEPTH}");
                    return Err(error_at(name, &text, reader.buffer_position(), reason));
                }
                let element = start(&tag);
                let element = element
                    .map_err(|it| error_at(name, &text, reader.buffer_position(), reason(&it)))?;
                let size = element.children.len() + 1;
                *left = left.checked_sub(size).ok_or_else(|| {
                    let reason = "the XML files have too many elements";
                    error_at(name, &text, reader.buffer_position(), reason)
                })?;
                open.push(element);
            }
            Event::End(_) => {
                if let Some(closed) = open.pop()
                    && let Some(parent) = open.last_mut()
                {
                    parent.children.push(closed);
                }
            }
            Event::Text(text) => current.text.push_str(&text.xml10_content()),
            Event::CData(text) => current.text.push_str(&text.xml10_content()),
            Event::GeneralRef(entity) => push_entity(&mut current.text, &entity)
                .map_err(|it| error_at(name, &text, reader.buffer_position(), reason(&it)))?,
            Event::Eof => break,
            Event::Empty(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::PI(_)
            | Event::DocType(_) => {}
        }
    }
    let (Some(holder), None) = (open.pop(), open.pop()) else {
        return Err(Error::new(name, "missing end tag"));
    };
    let mut roots = holder.children.into_iter();
    match (roots.next(), roots.next()) {
        (Some(root), None) => Ok(root),
        (None, _) => Err(Error::new(name, "this is not an XML file")),
        (_, Some(_)) => Err(Error::new(name, "more than one root element")),
    }
}

/// The text of a file. The declaration comes after UTF-8, because text that was decoded
/// before still has the declaration of its file.
fn decode<'d>(name: &str, data: &'d [u8]) -> Result<Cow<'d, str>, Error> {
    let detected = detect_encoding(data);
    let detected = detected.filter(|it| !matches!(it, DetectedEncoding::AsciiCompatible));
    let (encoding, start) = if let Some(detected) = detected {
        (detected.encoding(), detected.bom_len())
    } else if let Ok(text) = str::from_utf8(data) {
        return Ok(text.into());
    } else if let Ok(Event::Decl(declaration)) =
        Reader::from_str(&String::from_utf8_lossy(data)).read_event()
        && let Some(encoding) = declaration.encoder()
    {
        (encoding, 0)
    } else {
        let reason = "not an XML file, or its encoding is not declared";
        return Err(Error::new(name, reason));
    };
    let text = encoding::decode(&data[start..], encoding);
    text.map_err(|error| Error::new(name, error.to_string()))
}

fn reason(error: &quick_xml::Error) -> String {
    // Only the source of the error says what is wrong.
    let source = error.source().map(ToString::to_string);
    source.unwrap_or_else(|| error.to_string())
}

/// An error at a position in the text, counted in bytes.
fn error_at(name: &str, text: &str, position: u64, reason: impl Into<String>) -> Error {
    let position = usize::try_from(position).unwrap_or(usize::MAX);
    let before = text.bytes().take(position);
    let line = before.filter(|c| *c == b'\n').count() + 1;
    Error::new(format!("{name}, line {line}"), reason)
}

/// The element of a start tag, with its attributes.
fn start(tag: &BytesStart<'_>) -> Result<Element, quick_xml::Error> {
    let mut element = Element::new(tag.local_name().as_ref().to_owned());
    for attribute in tag.attributes() {
        let attribute = attribute?;
        let is_schema = attribute.key.as_ref().starts_with("xsi:");
        if is_schema || attribute.key.as_namespace_binding().is_some() {
            continue;
        }
        let name = format!("@{}", attribute.key.local_name().as_ref());
        let text = attribute.normalized_value(XmlVersion::Implicit1_0)?;
        element.children.push(Element::with_text(name, text.into()));
    }
    Ok(element)
}

/// Adds the text that a reference such as `&amp;` or `&#x41;` stands for.
fn push_entity(text: &mut String, entity: &str) -> Result<(), quick_xml::Error> {
    text.push_str(&unescape(&format!("&{entity};"))?);
    Ok(())
}

/// Writes the root element as Canonical XML 1.0, with line breaks and indentation between the
/// elements.
pub(crate) fn write(root: &Element) -> String {
    let mut out = String::new();
    write_element(&mut out, root, 0);
    out
}

fn write_element(out: &mut String, element: &Element, depth: usize) {
    out.push('<');
    out.push_str(&element.name);
    let attributes = element.children.iter().filter(|it| it.is_attribute());
    let mut attributes: Vec<_> = attributes.collect();
    // Canonical XML puts the declarations of namespaces first.
    attributes.sort_by_key(|it| (!it.name.starts_with("@xmlns"), &it.name));
    for attribute in attributes {
        write_attribute(out, &attribute.name[1..], &attribute.text);
    }
    out.push('>');
    for c in element.text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
    let mut children = element
        .children
        .iter()
        .filter(|it| !it.is_attribute())
        .peekable();
    if children.peek().is_some() {
        for child in children {
            write_line_break(out, depth + 1);
            write_element(out, child, depth + 1);
        }
        write_line_break(out, depth);
    }
    out.push_str("</");
    out.push_str(&element.name);
    out.push('>');
}

fn write_line_break(out: &mut String, depth: usize) {
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
}

fn write_attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
    out.push('"');
}
