//! Brings the elements of BCF 2.0 into the form of BCF 2.1.
//!
//! The elements themselves decide what is changed and not the version of the file, because some
//! programs state another version than the one that they write.

use std::collections::HashMap;

use crate::DateTime;
use crate::xml::tree::Element;

/// The names that BCF 2.0 gives single elements, with those of BCF 2.1. BCF 3.0 uses the first
/// ones for lists.
const NAMES: [(&str, &str); 3] = [
    ("DocumentReferences", "DocumentReference"),
    ("RelatedTopics", "RelatedTopic"),
    ("Bitmaps", "Bitmap"),
];

/// Changes the elements of a topic.
pub(super) fn upgrade_topic(markup: &mut Element) {
    let comments = markup.children.iter().filter(|it| it.is("Comment"));
    let date = |it: &&Element| it.text_of("Date")?.parse::<DateTime>().ok();
    let last = comments.max_by_key(|it| date(it).map(DateTime::timestamp_nanos));
    // The documentation of BCF 2.0: without a type and a status, a topic has those of the most
    // recent comment.
    let text = |name| last.and_then(|it| it.text_of(name)).map(str::to_owned);
    let (kind, status) = (text("Status"), text("VerbalStatus"));
    let Some(topic) = markup.child_mut("Topic") else {
        return;
    };
    rename(topic);
    if topic.text_of("@TopicType").is_none() && topic.text_of("@TopicStatus").is_none() {
        let kind = kind.map(|text| Element::with_text("@TopicType", text));
        let status = status.map(|text| Element::with_text("@TopicStatus", text));
        topic.children.extend(kind.into_iter().chain(status));
    }
}

/// Changes the elements of a viewpoint.
pub(super) fn upgrade_viewpoint(view: &mut Element) {
    rename(view);
    if let Some(components) = view.child_mut("Components") {
        upgrade_components(components);
    }
}

fn rename(element: &mut Element) {
    for child in &mut element.children {
        let name = NAMES.iter().find(|(name, _)| child.is(name));
        // A list only contains elements with the other name. The element `Bitmap` of a single
        // bitmap in BCF 2.0 is the type of the image, so it has a text.
        if let Some((_, name)) = name
            && !(child.children.iter()).any(|it| it.is(name) && it.text.trim().is_empty())
        {
            child.name = (*name).into();
        }
    }
}

/// Puts components with the attributes `Selected`, `Visible` and `Color` into lists.
fn upgrade_components(components: &mut Element) {
    let own = components.children.extract_if(.., |it| it.is("Component"));
    let own: Vec<_> = own.collect();
    if own.is_empty() {
        return;
    }
    let mut colors: Vec<(String, Vec<Element>)> = Vec::new();
    let mut places = HashMap::new();
    let (mut selected, mut visible, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
    for mut component in own {
        let color = component.take("@Color").map(|it| it.text);
        let is_selected = component.take("@Selected").is_some_and(|it| is_true(&it));
        let color = color.filter(|it| !it.trim().is_empty());
        let is_visible = component.take("@Visible").is_none_or(|it| is_true(&it));
        // The documentation of BCF 2.0: what is selected or has a color is visible.
        let is_visible = is_visible || is_selected || color.is_some();
        if let Some(color) = color {
            let at = *places.entry(color).or_insert_with_key(|color| {
                colors.push((color.clone(), Vec::new()));
                colors.len() - 1
            });
            colors[at].1.push(component.clone());
        }
        if is_selected {
            selected.push(component.clone());
        }
        if is_visible {
            visible.push(component);
        } else {
            hidden.push(component);
        }
    }
    let list = |name: &'static str, children| Element {
        children,
        ..Element::new(name)
    };
    // Also from there: if there are hidden components, all others are visible.
    // Otherwise only those that are listed are visible.
    let (default, exceptions) = if hidden.is_empty() {
        ("false", visible)
    } else {
        ("true", hidden)
    };
    let default = Element::with_text("@DefaultVisibility", default.to_owned());
    let visibility = list("Visibility", vec![default, list("Exceptions", exceptions)]);
    let colors = colors.into_iter().map(|(color, mut children)| {
        children.push(Element::with_text("@Color", color));
        list("Color", children)
    });
    let coloring = list("Coloring", colors.collect());
    (components.children).extend([list("Selection", selected), visibility, coloring]);
}

/// Whether an attribute is true. Some programs write it in another way than XML does.
pub(super) fn is_true(attribute: &Element) -> bool {
    matches!(attribute.text.trim(), "true" | "True" | "TRUE" | "1")
}
