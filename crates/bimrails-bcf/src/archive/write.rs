use std::collections::{HashMap, HashSet};

use super::container::Archive;
use super::{bitmaps, extensions, viewpoints};
use crate::format::image_type;
use crate::model::Document;
use crate::xml::binding::Bindings;
use crate::xml::tree::{self, Element};
use crate::xml::write as xml;
use crate::{Error, Version};

/// Writes a document that has no notices which prevent it.
pub(super) fn write(document: &Document) -> Result<Vec<u8>, Error> {
    let mut root = Element::default();
    xml::write(document, Document::BINDINGS, &mut root, document.version);
    xml::arrange(&mut root);
    let mut writer = Writer {
        archive: Archive::new(),
        version: document.version,
        names: HashMap::new(),
    };
    if let Some(version) = root.take("Version") {
        writer.xml("bcf.version", &version)?;
    }
    writer.project(&mut root)?;
    writer.documents(root.take("DocumentInfo"))?;
    for child in root.children {
        if child.is("Markup") {
            writer.topic(child)?;
        } else if child.is("File") {
            writer.file("", &child)?;
        }
    }
    writer.archive.finish()
}

struct Writer {
    archive: Archive,
    version: Version,
    /// The names of the documents by their GUIDs.
    names: HashMap<String, String>,
}

impl Writer {
    fn xml(&mut self, path: &str, root: &Element) -> Result<(), Error> {
        self.archive.add(path, tree::write(root).as_bytes())
    }

    fn file(&mut self, folder: &str, file: &Element) -> Result<(), Error> {
        let path = file.text_of("@Path").unwrap_or_default();
        self.content(&format!("{folder}{path}"), file)
    }

    /// Writes the file whose content is in a child of the element.
    fn content(&mut self, path: &str, element: &Element) -> Result<(), Error> {
        let content = element.child("Content").and_then(|it| it.data.as_ref());
        self.archive.add(path, content.map_or(&[], |it| it))
    }

    fn project(&mut self, root: &mut Element) -> Result<(), Error> {
        let extensions = root.take("Extensions");
        if let Version::V3_0 = self.version {
            if let Some(project) = root.take("ProjectInfo") {
                self.xml("project.bcfp", &project)?;
            }
            let extensions = extensions.unwrap_or_else(|| Element::new("Extensions"));
            return self.xml("extensions.xml", &extensions);
        }
        let project = root.take("ProjectExtension");
        if project.is_none() && extensions.is_none() {
            return Ok(());
        }
        let mut project = project.unwrap_or_else(|| Element::new("ProjectExtension"));
        // The element is required, also if there is no such file.
        let mut schema = Element::new("ExtensionSchema");
        if let Some(extensions) = extensions {
            "extensions.xsd".clone_into(&mut schema.text);
            self.xml("extensions.xsd", &extensions::to_schema(&extensions))?;
        }
        project.children.push(schema);
        self.xml("project.bcfp", &project)
    }

    fn documents(&mut self, info: Option<Element>) -> Result<(), Error> {
        let Some(mut info) = info else { return Ok(()) };
        for document in &mut info.descend(&["Documents"]).children {
            let guid = document.text_of("@Guid").unwrap_or_default();
            // BCF 2.1 has no list of the documents, so the path contains the name.
            let name = document.text_of("Filename");
            let name = name.filter(|_| self.version == Version::V2_1);
            let path = name.map_or_else(|| guid.to_owned(), |name| format!("{guid}/{name}"));
            self.names.insert(guid.to_owned(), path.clone());
            self.content(&format!("Documents/{path}"), document)?;
            document.take("Content");
        }
        match self.version {
            Version::V2_1 => Ok(()),
            Version::V3_0 => self.xml("documents.xml", &info),
        }
    }

    fn topic(&mut self, mut markup: Element) -> Result<(), Error> {
        let files: Vec<_> = (markup.children.extract_if(.., |it| it.is("File"))).collect();
        let topic = markup.descend(&["Topic"]);
        let folder = format!("{}/", topic.text_of("@Guid").unwrap_or_default());
        if let Version::V2_1 = self.version {
            let references = topic.children.iter_mut();
            for reference in references.filter(|it| it.is("DocumentReference")) {
                self.reference(reference);
            }
        }
        let paths = files.iter().filter_map(|it| it.text_of("@Path"));
        // A file and a folder cannot have the same name.
        let paths = paths.flat_map(|path| {
            let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
            folders.chain([path])
        });
        let mut names = Names {
            version: self.version,
            is_main: false,
            taken: paths.map(str::to_lowercase).collect(),
            numbers: HashMap::new(),
        };
        let mut written = Vec::new();
        let viewpoints = viewpoints(&mut markup);
        let mut own = viewpoints.iter();
        let main = own.position(|it| it.child("VisualizationInfo").is_some());
        for (number, viewpoint) in viewpoints.into_iter().enumerate() {
            names.is_main = names.version == Version::V2_1 && number == main.unwrap_or(0);
            take_files(viewpoint, &mut names, &mut written);
        }
        self.xml(&format!("{folder}markup.bcf"), &markup)?;
        for (name, element) in written {
            let path = format!("{folder}{name}");
            match &element.data {
                Some(data) => self.archive.add(&path, data)?,
                None => self.xml(&path, &element)?,
            }
        }
        files.iter().try_for_each(|file| self.file(&folder, file))
    }

    /// Gives a reference to a document the form of BCF 2.1, which has only one element for paths
    /// and addresses.
    fn reference(&self, reference: &mut Element) {
        let guid = reference.take("DocumentGuid").map(|it| it.text);
        let url = reference.take("Url").map(|it| it.text);
        let is_external = guid.is_none();
        let path = guid.map(|guid| {
            let path = self.names.get(&guid).unwrap_or(&guid);
            format!("../Documents/{path}")
        });
        if let Some(target) = path.or(url) {
            let flag = Element::with_text("@isExternal", is_external.to_string());
            let target = Element::with_text("ReferencedDocument", target);
            reference.children.splice(0..0, [flag, target]);
        }
    }
}

/// Replaces the content of the files of a viewpoint by their names. The files are added to
/// `written`, those with XML as an element without data.
fn take_files(viewpoint: &mut Element, names: &mut Names, written: &mut Vec<(String, Element)>) {
    let guid = viewpoint.text_of("@Guid").unwrap_or_default().to_owned();
    if let Some(snapshot) = viewpoint.child_mut("Snapshot")
        && let Some(data) = snapshot.data.take()
    {
        let extension = image_type(&data).unwrap_or("png");
        snapshot.text = names.add("snapshot", &guid, extension);
        written.push((snapshot.text.clone(), Element::with_data("", data)));
    }
    let Some(mut view) = viewpoint.take("VisualizationInfo") else {
        return;
    };
    let name = names.add("viewpoint", &guid, "bcfv");
    for bitmap in bitmaps(&mut view) {
        if let Some(image) = bitmap.child_mut("Reference")
            && let Some(data) = image.data.take()
        {
            let extension = image_type(&data).unwrap_or("png");
            image.text = names.add("bitmap", &guid, extension);
            written.push((image.text.clone(), Element::with_data("", data)));
            let format = match names.version {
                Version::V2_1 => Element::with_text("Bitmap", extension.to_uppercase()),
                Version::V3_0 => Element::with_text("Format", extension.to_owned()),
            };
            bitmap.children.insert(0, format);
        }
    }
    // BCF 2.1 requires the element, which can be empty.
    if let (Version::V2_1, Some(components)) = (names.version, view.child_mut("Components"))
        && components.child("Visibility").is_none()
    {
        components.children.push(Element::new("Visibility"));
        xml::arrange(components);
    }
    view.children.push(Element::with_text("@Guid", guid));
    let file = Element::with_text("Viewpoint", name.clone());
    viewpoint.children.insert(0, file);
    written.push((name, view));
}

/// The names of the files in the folder of a topic.
struct Names {
    version: Version,
    /// Whether the names are for the first viewpoint with a camera or components in BCF 2.1. The
    /// documentation asks for `viewpoint.bcfv` and `snapshot.png` as its names.
    is_main: bool,
    /// The names in lower case.
    taken: HashSet<String>,
    /// How many names there are with the same kind and GUID.
    numbers: HashMap<String, usize>,
}

impl Names {
    /// Returns a name that no other file has.
    fn add(&mut self, kind: &str, guid: &str, extension: &str) -> String {
        let short = format!("{kind}.{extension}");
        if self.is_main && self.taken.insert(short.clone()) {
            return short;
        }
        let stem = format!("{kind}-{guid}");
        loop {
            let number = self.numbers.entry(stem.clone()).or_default();
            *number += 1;
            let name = match *number {
                1 => format!("{stem}.{extension}"),
                number => format!("{stem}-{number}.{extension}"),
            };
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }
}
