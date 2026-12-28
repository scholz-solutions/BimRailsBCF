//! Reading and writing BCF files, which are ZIP archives with several XML files and images.
//!
//! [`read`] puts all files of an archive into one tree of elements, which the tables of the model
//! describe, and [`mod@write`] takes such a tree apart again. The tree has the elements of the XML
//! files and these:
//!
//! - `Version`, `ProjectInfo` and the other root elements next to each other
//! - `VisualizationInfo` in the viewpoint that names its file
//! - `Extensions` with the values of the schema `extensions.xsd` of BCF 2.1, each named after its
//!   type
//! - `DocumentInfo` as in BCF 3.0 with the `Content` of the documents, also for BCF 2.1
//! - `File` with `@Path` and `Content` for each file that nothing else describes

mod container;
mod extensions;
mod legacy;
mod read;
mod write;

use crate::Error;
use crate::model::Document;
use crate::xml::tree::Element;

impl Document {
    /// Reads a BCF file.
    ///
    /// `data` is the content of a file of BCF 2.0, 2.1 or 3.0. The document of a file of BCF 2.0
    /// has the version 2.1.
    ///
    /// Every field can be missing, and elements can be in any order and in the form of any of
    /// these versions. Unknown elements, unknown attributes and comments of XML are ignored, and
    /// missing when the document is written again. If the model has room for only one of several
    /// elements, the first one counts. Elements without content count as missing.
    ///
    /// In BCF 2.0, comments have a status and a verbal status. Those of the most recent comment
    /// become the type and the status of the topic if it has neither. All others are lost.
    ///
    /// Texts are kept as they are, even if BCF does not allow them. Only GUIDs and colors get the
    /// form that BCF asks for if their meaning is clear, e.g. a GUID in upper case.
    ///
    /// Numbers, dates and truth values that cannot be read as such count as missing. A date can
    /// also be written in some ways that XML does not know: with a space instead of the `T`,
    /// without a colon in the time zone, or without seconds or the whole time, which is then
    /// midnight.
    ///
    /// Files that BCF has no field for are kept in [`files`](Self::files) and
    /// [`Topic::files`](crate::model::Topic::files). If an XML file names a file that the archive
    /// does not have, the name is lost, except for those that are fields of the model.
    ///
    /// Errors in the XML are not repaired. The parser tolerates a few, e.g. a lone `&` in a text.
    ///
    /// # Errors
    ///
    /// If the data is not a ZIP archive, is encrypted or damaged, is no BCF, or has another
    /// version. If one of its XML files is truncated, is not correct XML, is nested too deeply or
    /// has another root element than BCF asks for. If the files together have more than 1 GiB, or
    /// their XML more than 5 million elements and attributes.
    pub fn from_bcf(data: impl AsRef<[u8]>) -> Result<Self, Error> {
        read::read(data.as_ref())
    }

    /// Writes the document as a BCF file of its [`version`](Self::version).
    ///
    /// The XML in it is valid by the schemas of BCF. [`notices`](Self::notices) says what
    /// prevents that. [`from_bcf`](Self::from_bcf) reads the same document again, except that blank
    /// texts are missing and some texts get the form that BCF asks for, e.g. a GUID in upper case.
    ///
    /// The XML is Canonical XML 1.0: UTF-8 without an XML declaration, empty elements as start and
    /// end tag, and sorted attributes in double quotes. The same document always results in the
    /// same bytes. The names of the files in the archive are made from the GUIDs. In BCF 2.1, the
    /// files of the first viewpoint of a topic are called `viewpoint.bcfv` and `snapshot.png`, or
    /// `snapshot.jpg` for a JPEG, because some programs only read these.
    ///
    /// # Errors
    ///
    /// If one of the [`notices`](Self::notices) prevents writing. The error is the first of them.
    pub fn to_bcf(&self) -> Result<Vec<u8>, Error> {
        let mut notices = self.notices().into_iter();
        if let Some(notice) = notices.find(|it| it.prevents_writing) {
            return Err(Error::new(notice.path, notice.text));
        }
        write::write(self)
    }
}

/// The children of an element and those in the list with the name. BCF 2.1 has no such lists,
/// so either can be what is looked for.
fn children<'e>(element: &'e mut Element, list: &str) -> Vec<&'e mut Element> {
    let mut found = Vec::new();
    for child in &mut element.children {
        if child.is(list) {
            found.extend(&mut child.children);
        } else {
            found.push(child);
        }
    }
    found
}

/// The viewpoints of a topic, in the form of any version.
fn viewpoints(markup: &mut Element) -> Vec<&mut Element> {
    let mut found = Vec::new();
    for child in &mut markup.children {
        if child.is("Viewpoints") {
            found.push(child);
        } else if child.is("Topic") {
            let lists = child.children.iter_mut().filter(|it| it.is("Viewpoints"));
            found.extend(lists.flat_map(|list| &mut list.children));
        }
    }
    found
}

/// The bitmaps in a viewpoint, in the form of any version.
fn bitmaps(view: &mut Element) -> Vec<&mut Element> {
    let children = children(view, "Bitmaps").into_iter();
    children.filter(|it| it.is("Bitmap")).collect()
}
