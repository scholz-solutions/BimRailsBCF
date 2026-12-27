use std::collections::{HashMap, HashSet};

use super::container::{Files, inside, parent, resolve};
use super::{bitmaps, children, extensions, legacy, viewpoints};
use crate::format::{Format, is_guid};
use crate::model::Document;
use crate::xml::binding::Form;
use crate::xml::read::Read;
use crate::xml::tree::{self, Element};
use crate::{Data, Error, Version};

pub(super) fn read(data: &[u8]) -> Result<Document, Error> {
    let files = Files::open(data)?;
    let name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let markups = files.paths().filter(|path| name(path) == "markup.bcf");
    let markups: Vec<_> = markups.map(str::to_owned).collect();
    let versions = files.paths().filter(|path| name(path) == "bcf.version");
    let version = versions.min_by_key(|path| path.len()).map(str::to_owned);
    let Some(first) = version.as_ref().or(markups.first()) else {
        let reason = "there is neither a `bcf.version` nor a `markup.bcf`";
        return Err(Error::new("BCF", reason));
    };
    // Some archives have all files in one more folder.
    let folder = match &version {
        Some(_) => parent(first).to_owned(),
        None => parent(parent(first)).to_owned(),
    };
    let mut archive = Archive {
        version: Version::V2_1,
        root: Element::default(),
        files,
        folder,
        documents: HashMap::new(),
        left: MAX_ELEMENTS,
    };
    archive.version(version.as_deref())?;
    archive.project()?;
    archive.documents()?;
    for path in markups {
        archive.topic(&path)?;
    }
    archive.rest();
    let (root, version) = (archive.root, archive.version);
    let document = Document::read(&root, Form::Xml(version));
    Ok(document.unwrap_or_else(|| Document::new(version)))
}

/// How many elements and attributes the XML files of an archive may have together. Real files
/// stay far below this. In memory, they are much larger than in the file.
const MAX_ELEMENTS: usize = 5_000_000;

/// An archive while its files are put together.
struct Archive {
    version: Version,
    root: Element,
    files: Files,
    /// The folder with the file `bcf.version`.
    folder: String,
    /// The GUIDs of the documents by the paths of their files, in lower case.
    documents: HashMap<String, String>,
    /// How many more elements and attributes the XML files may have.
    left: usize,
}

impl Archive {
    fn path(&self, name: &str) -> String {
        resolve(&self.folder, name)
    }

    /// Reads an XML file if it exists.
    fn xml(&mut self, path: &str) -> Result<Option<Element>, Error> {
        let data = self.files.get(path).filter(|data| !data.is_empty());
        data.map(|data| tree::parse(path, &data, &mut self.left))
            .transpose()
    }

    fn version(&mut self, path: Option<&str>) -> Result<(), Error> {
        // The version can also be told from the other files.
        let file = path.and_then(|path| self.xml(path).ok().flatten());
        let stated = file.as_ref().and_then(|file| file.text_of("@VersionId"));
        self.version = match stated {
            Some("2" | "2.0" | "2.1") => Version::V2_1,
            Some("3" | "3.0") => Version::V3_0,
            Some(other) => {
                let reason = format!("BCF `{other}` is not supported, only 2.0, 2.1 and 3.0");
                return Err(Error::new("bcf.version", reason));
            }
            None if self.files.contain(&self.path("extensions.xml")) => Version::V3_0,
            None => Version::V2_1,
        };
        let version = self.version.to_string();
        let element = Element::with_text("@VersionId", version);
        let mut version = Element::new("Version");
        version.children.push(element);
        self.root.children.push(version);
        Ok(())
    }

    fn project(&mut self) -> Result<(), Error> {
        let project = self.xml(&self.path("project.bcfp"))?;
        let schema = project
            .as_ref()
            .and_then(|it| it.text_of("ExtensionSchema"));
        let schema = schema.map(|name| self.path(name));
        let schema = schema.filter(|path| self.files.contain(path));
        let schema = schema.unwrap_or_else(|| self.path("extensions.xsd"));
        let mut extensions = self.xml(&self.path("extensions.xml"))?;
        if extensions.is_none() {
            let schema = self.xml(&schema)?;
            extensions = schema.as_ref().map(extensions::from_schema);
        }
        self.root
            .children
            .extend(project.into_iter().chain(extensions));
        Ok(())
    }

    /// Reads the documents that `documents.xml` lists, and those that are where this library
    /// writes them for BCF 2.1.
    fn documents(&mut self) -> Result<(), Error> {
        let info = self.xml(&self.path("documents.xml"))?;
        let mut info = info.unwrap_or_else(|| Element::new("DocumentInfo"));
        let mut guids = HashSet::new();
        let list = info.descend(&["Documents"]);
        for document in &mut list.children {
            let guid = document.text_of("@Guid").unwrap_or_default();
            let folder = self.path("Documents");
            let content = self.files.get(&format!("{folder}/{guid}"));
            let guid = Format::Guid.tidy(guid);
            let content = content.or_else(|| self.files.get(&format!("{folder}/{guid}")));
            let path = format!("{folder}/{guid}").to_lowercase();
            self.documents.insert(path, guid.clone());
            guids.insert(guid);
            document.children.extend(content.map(content_of));
        }
        let folder = self.path("Documents");
        for path in self.files.rest_in(&folder) {
            let own = inside(&folder, &path).unwrap_or_default();
            let guid = Format::Guid.tidy(own.split('/').next().unwrap_or_default());
            if is_guid(&guid) {
                // A folder can have several files, but a GUID only belongs to one of them.
                let is_new = guids.insert(guid.clone());
                let content = self.files.get(&path);
                let guid = if is_new {
                    guid
                } else {
                    self.guid_of(&path, content.as_ref())
                };
                self.documents.insert(path.to_lowercase(), guid.clone());
                // Only BCF 3.0 requires a name.
                let has_name = own.contains('/') || self.version == Version::V3_0;
                let name = own.rsplit('/').next().filter(|_| has_name);
                let name = name.unwrap_or_default().to_owned();
                list.children.push(document_of(&guid, &name, content));
            }
        }
        self.root.children.push(info);
        Ok(())
    }

    fn topic(&mut self, path: &str) -> Result<(), Error> {
        let Some(mut markup) = self.xml(path)? else {
            return Ok(());
        };
        if !markup.is("Markup") {
            return Err(Error::new(path, "the root element is not `Markup`"));
        }
        legacy::upgrade_topic(&mut markup);
        let folder = parent(path);
        let topic = markup.descend(&["Topic"]);
        if topic.text_of("@Guid").is_none() {
            let name = folder.rsplit('/').next().unwrap_or(folder);
            let guid = Element::with_text("@Guid", name.to_owned());
            topic.children.push(guid);
        }
        self.references(topic, folder);
        self.viewpoints(&mut markup, folder)?;
        self.keep(&mut markup, folder);
        // Without a folder of its own, all files would be those of the topic.
        if folder != self.folder {
            for path in self.files.rest_in(folder) {
                if let (Some(own), Some(data)) = (inside(folder, &path), self.files.get(&path)) {
                    markup.children.push(file_of(own, data));
                }
            }
        }
        self.root.children.push(markup);
        Ok(())
    }

    /// Gives the references of a topic to documents the form of BCF 3.0: files in the archive
    /// become documents with a GUID.
    fn references(&mut self, topic: &mut Element, folder: &str) {
        for reference in children(topic, "DocumentReferences") {
            let Some(target) = reference.take("ReferencedDocument") else {
                continue;
            };
            let path = resolve(folder, &target.text);
            let name = path.rsplit('/').next().unwrap_or_default();
            let name = Format::Guid.tidy(name);
            let documents = self.path("Documents").to_lowercase();
            let is_document = parent(&path).to_lowercase() == documents && is_guid(&name);
            let guid = if is_document {
                name
            } else if (reference.child("@isExternal")).is_some_and(legacy::is_true)
                || target.text.trim().is_empty()
                || !self.files.contain(&path)
            {
                reference
                    .children
                    .push(Element::with_text("Url", target.text));
                continue;
            } else {
                self.document(&path)
            };
            let guid = Element::with_text("DocumentGuid", guid);
            reference.children.push(guid);
        }
    }

    /// The GUID of the document with the file at `path`, which is added to the documents if it is
    /// not one of them yet.
    fn document(&mut self, path: &str) -> String {
        if let Some(guid) = self.documents.get(&path.to_lowercase()) {
            return guid.clone();
        }
        let content = self.files.get(path);
        let guid = self.guid_of(path, content.as_ref());
        self.documents.insert(path.to_lowercase(), guid.clone());
        let name = path.rsplit('/').next().unwrap_or(path);
        let document = document_of(&guid, name, content);
        let documents = self.root.descend(&["DocumentInfo", "Documents"]);
        documents.children.push(document);
        guid
    }

    /// A GUID for a document that has none. It is always the same for the same path and content,
    /// so that the same document in two archives is recognised, and others are not mixed up.
    fn guid_of(&self, path: &str, content: Option<&Data>) -> String {
        let path = inside(&self.folder, path).unwrap_or(path).to_lowercase();
        let content = content.map_or(&[][..], |content| content);
        // The algorithm is FNV-1a. No path contains a zero.
        let bytes = path.bytes().chain([0]).chain(content.iter().copied());
        let hash = bytes.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)
        });
        // The digits for version 8 of a GUID, which is for any algorithm.
        let mut digits = format!("{hash:032x}");
        digits.replace_range(12..13, "8");
        digits.replace_range(16..17, "8");
        Format::Guid.tidy(&digits)
    }

    /// Keeps the files that not only references to documents lead to, but also those to models
    /// or data, or an address. These do not change when a file becomes a document.
    fn keep(&mut self, markup: &mut Element, folder: &str) {
        let mut own: Vec<_> = markup.child("Header").into_iter().collect();
        let mut named = Vec::new();
        while let Some(element) = own.pop() {
            own.extend(
                element
                    .children
                    .iter()
                    .filter(|it| it.is("Files") || it.is("File")),
            );
            named.extend(element.text_of("Reference").map(str::to_owned));
        }
        let snippet = markup.child("Topic").and_then(|it| it.child("BimSnippet"));
        let snippet = snippet.and_then(|it| it.text_of("Reference"));
        named.extend(snippet.map(str::to_owned));
        if let Some(topic) = markup.child_mut("Topic") {
            let references = children(topic, "DocumentReferences").into_iter();
            named.extend(references.filter_map(|it| it.text_of("Url").map(str::to_owned)));
        }
        for path in named.iter().map(|path| resolve(folder, path)) {
            if self.documents.contains_key(&path.to_lowercase()) {
                self.files.keep(&path);
            }
        }
    }

    /// Puts the files that the viewpoints of a topic name into them.
    fn viewpoints(&mut self, markup: &mut Element, folder: &str) -> Result<(), Error> {
        for viewpoint in viewpoints(markup) {
            self.viewpoint(viewpoint, folder)?;
        }
        // Some topics do not mention their viewpoints.
        for path in self.files.rest_in(folder) {
            let name = inside(folder, &path).unwrap_or_default();
            if name.contains('/') || !name.to_lowercase().ends_with(".bcfv") {
                continue;
            }
            let stem = name.get(..name.len() - ".bcfv".len()).unwrap_or(name);
            let stem = match stem.to_lowercase().as_str() {
                "viewpoint" => "snapshot".to_owned(),
                _ => stem.to_owned(),
            };
            let snapshots = [format!("{stem}.png"), format!("{stem}.jpg")];
            let mut snapshots = snapshots.into_iter();
            let snapshot = snapshots.find(|it| self.files.is_unused(&resolve(folder, it)));
            let mut viewpoint = Element::new("Viewpoints");
            let file = Element::with_text("Viewpoint", name.to_owned());
            let snapshot = snapshot.map(|it| Element::with_text("Snapshot", it));
            viewpoint
                .children
                .extend([file].into_iter().chain(snapshot));
            self.viewpoint(&mut viewpoint, folder)?;
            // A field is only read from one place, so all viewpoints have to be in the same.
            if self.version == Version::V3_0 && markup.child("Viewpoints").is_none() {
                viewpoint.name = "ViewPoint".into();
                markup
                    .descend(&["Topic", "Viewpoints"])
                    .children
                    .push(viewpoint);
            } else {
                markup.children.push(viewpoint);
            }
        }
        Ok(())
    }

    fn viewpoint(&mut self, viewpoint: &mut Element, folder: &str) -> Result<(), Error> {
        self.fill(viewpoint.child_mut("Snapshot"), folder);
        let Some(path) = viewpoint.text_of("Viewpoint") else {
            return Ok(());
        };
        let Some(mut view) = self.xml(&resolve(folder, path))? else {
            return Ok(());
        };
        if !view.is("VisualizationInfo") {
            let reason = "the root element is not `VisualizationInfo`";
            return Err(Error::new(resolve(folder, path), reason));
        }
        legacy::upgrade_viewpoint(&mut view);
        if viewpoint.text_of("@Guid").is_none() {
            viewpoint.children.extend(view.take("@Guid"));
        }
        for bitmap in bitmaps(&mut view) {
            self.fill(bitmap.child_mut("Reference"), folder);
        }
        viewpoint.children.push(view);
        Ok(())
    }

    /// Adds the content of the file that the text of an element names. Its path should start in
    /// the folder of the topic, but some start in that of the archive.
    fn fill(&mut self, element: Option<&mut Element>, folder: &str) {
        if let Some(element) = element {
            let data = self.files.get(&resolve(folder, &element.text));
            let data = data.or_else(|| self.files.get(&self.path(&element.text)));
            element.data = data;
        }
    }

    /// Adds the files that no other part of the document has.
    fn rest(&mut self) {
        let files = self.files.rest().map(|(path, data)| {
            let own = inside(&self.folder, path).unwrap_or(path);
            file_of(own, data.clone())
        });
        self.root.children.extend(files);
    }
}

fn content_of(data: Data) -> Element {
    Element::with_data("Content", data)
}

fn file_of(path: &str, data: Data) -> Element {
    let mut file = Element::new("File");
    let path = Element::with_text("@Path", path.to_owned());
    file.children = vec![path, content_of(data)];
    file
}

fn document_of(guid: &str, name: &str, content: Option<Data>) -> Element {
    let mut document = Element::new("Document");
    let guid = Element::with_text("@Guid", guid.to_owned());
    let name = Element::with_text("Filename", name.to_owned());
    document.children = vec![guid, name];
    document.children.extend(content.map(content_of));
    document
}
