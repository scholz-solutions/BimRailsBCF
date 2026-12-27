//! The schema `extensions.xsd` of BCF 2.1, which lists the values that BCF 3.0 has in
//! `extensions.xml`.

use crate::xml::tree::Element;

/// The types in the schema with the elements for their values.
const TYPES: [(&str, &str, &str); 7] = [
    ("TopicType", "TopicTypes", "TopicType"),
    ("TopicStatus", "TopicStatuses", "TopicStatus"),
    ("Priority", "Priorities", "Priority"),
    ("TopicLabel", "TopicLabels", "TopicLabel"),
    ("UserIdType", "Users", "User"),
    ("SnippetType", "SnippetTypes", "SnippetType"),
    ("Stage", "Stages", "Stage"),
];

/// The values in a schema as the element `Extensions`.
pub(super) fn from_schema(schema: &Element) -> Element {
    let mut extensions = Element::new("Extensions");
    let mut types = Vec::new();
    find("simpleType", schema, &mut types);
    for (name, list, value) in TYPES {
        let own = types.iter().filter(|it| it.text_of("@name") == Some(name));
        let mut values = Vec::new();
        own.for_each(|own| find("enumeration", own, &mut values));
        let values = values.iter().filter_map(|it| it.child("@value"));
        let values = values.map(|it| Element::with_text(value, it.text.clone()));
        let mut list = Element::new(list);
        list.children.extend(values);
        extensions.children.push(list);
    }
    extensions
}

/// Collects the elements with this name at any depth.
fn find<'e>(name: &str, element: &'e Element, found: &mut Vec<&'e Element>) {
    for child in &element.children {
        if child.is(name) {
            found.push(child);
        } else {
            find(name, child, found);
        }
    }
}

/// The schema with the values of the element `Extensions`.
pub(super) fn to_schema(extensions: &Element) -> Element {
    let attribute = |name, text: &str| Element::with_text(name, text.to_owned());
    let mut redefine = Element::new("xs:redefine");
    redefine
        .children
        .push(attribute("@schemaLocation", "markup.xsd"));
    for (name, list, _) in TYPES {
        let Some(list) = extensions.child(list) else {
            continue;
        };
        let mut restriction = Element::new("xs:restriction");
        restriction.children.push(attribute("@base", name));
        for value in &list.children {
            let mut enumeration = Element::new("xs:enumeration");
            enumeration.children.push(attribute("@value", &value.text));
            restriction.children.push(enumeration);
        }
        let mut own = Element::new("xs:simpleType");
        own.children.push(attribute("@name", name));
        own.children.push(restriction);
        redefine.children.push(own);
    }
    let mut schema = Element::new("xs:schema");
    let namespace = "http://www.w3.org/2001/XMLSchema";
    schema.children.push(attribute("@xmlns:xs", namespace));
    schema.children.push(redefine);
    schema
}
