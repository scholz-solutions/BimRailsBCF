use super::binding::{Binding, Form};
use super::tree::Element;
use crate::Version;
use crate::node::{Leaf, Node, filled, present};
use crate::rules::{self, Cx, Holds, holds};

/// Elements that come before all others in the element that contains them, in this order. The
/// others have the order of the fields.
const FIRST: [&str; 6] = [
    "Header",
    "Topic",
    "ViewSetupHints",
    "Selection",
    "Visibility",
    "Coloring",
];

/// Writes the parts of a value into `element`. Those that are empty are left out. The order of
/// the elements is only right after [`arrange`].
pub(crate) fn write(
    node: &dyn Node,
    bindings: &[Binding],
    element: &mut Element,
    version: Version,
) {
    let present = present(node);
    let cx = &Cx {
        version,
        fields: &present,
    };
    for (member, slot) in node.parts() {
        // A choice has bindings for all variants, but only one of them is a part.
        let mut own = bindings.iter();
        let Some(binding) = own.find(|it| it.member.name == member.name) else {
            continue;
        };
        let Some((last, above)) = binding.path(Form::Xml(version)).split_last() else {
            continue;
        };
        let values = filled(slot);
        if values.is_empty() && holds(member.blank, cx).is_some() {
            element.descend(above).children.push(Element::new(*last));
        }
        for (_, value) in values {
            if matches!(*last, "." | "*") {
                write(value, binding.inner, element.descend(above), version);
                continue;
            }
            let mut child = Element::new(*last);
            match value.leaf() {
                Some(Leaf::Text(text)) => {
                    let format = rules::value(member.format, cx);
                    child.text = format.map_or_else(|| text.to_owned(), |it| it.tidy(text));
                }
                Some(Leaf::Flag(flag)) => child.text = flag.to_string(),
                Some(Leaf::Integer(number)) => child.text = number.to_string(),
                Some(Leaf::Number(number)) => child.text = number.to_string(),
                Some(Leaf::DateTime(date)) => child.text = date.to_string(),
                Some(Leaf::Data(data)) => child.data = Some(data.clone()),
                None => write(value, binding.inner, &mut child, version),
            }
            // Each attribute with a value of a list has an element of its own.
            if let (Holds::Many, true, [above @ .., own]) =
                (member.holds, last.starts_with('@'), above)
            {
                let mut holder = Element::new(*own);
                holder.children.push(child);
                element.descend(above).children.push(holder);
            } else {
                element.descend(above).children.push(child);
            }
        }
    }
}

/// Puts the children of every element into the order that the schemas ask for.
pub(crate) fn arrange(element: &mut Element) {
    let place = |it: &Element| FIRST.iter().position(|name| it.name == *name);
    (element.children).sort_by_key(|it| place(it).unwrap_or(FIRST.len()));
    element.children.iter_mut().for_each(arrange);
}
