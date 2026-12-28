//! The schema `extensions.xsd` of BCF 2.1, which lists the values that BCF 3.0 has in
//! `extensions.xml`.

use crate::xml::tree::Element;

/// The values in a schema as children of the element `Extensions`, each named after its type.
pub(super) fn from_schema(schema: &Element) -> Element {
    let mut extensions = Element::new("Extensions");
    let mut types = Vec::new();
    find("simpleType", schema, &mut types);
    for own in types {
        let name = own.text_of("@name").unwrap_or_default();
        let mut values = Vec::new();
        find("enumeration", own, &mut values);
        let values = values.iter().filter_map(|it| it.child("@value"));
        let values = values.map(|it| Element::with_text(name.to_owned(), it.text.clone()));
        extensions.children.extend(values);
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
    let types = extensions.children.chunk_by(|a, b| a.name == b.name);
    let types = types.map(|own| {
        let name = &own[0].name;
        let values = own.iter().map(|it| {
            let value = attribute("@value", &it.text);
            Element::with_children("xs:enumeration", [value])
        });
        let values = [attribute("@base", name)].into_iter().chain(values);
        let restriction = Element::with_children("xs:restriction", values);
        Element::with_children("xs:simpleType", [attribute("@name", name), restriction])
    });
    let location = attribute("@schemaLocation", "markup.xsd");
    let redefine = Element::with_children("xs:redefine", [location].into_iter().chain(types));
    let namespace = attribute("@xmlns:xs", "http://www.w3.org/2001/XMLSchema");
    Element::with_children("xs:schema", [namespace, redefine])
}
