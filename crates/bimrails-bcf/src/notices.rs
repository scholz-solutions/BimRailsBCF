//! What a person should know about a document: what is missing or wrong in it.
//!
//! The rules for single fields are annotations of the model. Those that compare several parts of
//! a document are here.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::format::{Format, image_type, is_guid, wrong_char};
use crate::model::{ArchiveFile, Bitmap, Comment, Document, Topic, Viewpoint};
use crate::node::{Leaf, Node, Path, filled, present};
use crate::rules::{self, Clause, Cx, Member, holds};
use crate::{Data, Number, Version};

/// Something in a document that a person should look at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Notice {
    /// The path of the field, e.g. `topics[0].comments[1].author`. Indices start at 0.
    pub path: String,
    /// What it is about.
    pub kind: NoticeKind,
    /// Whether [`Document::to_bcf`] fails because of it.
    pub prevents_writing: bool,
    /// The notice for a person, e.g. `must be greater than 0`.
    pub text: String,
}

/// The kinds of a [`Notice`]. The last three are for changes by [`Document::convert`], all others
/// come from [`Document::notices`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NoticeKind {
    /// The version of BCF requires the field.
    Missing,
    /// The value is not as it has to be, e.g. a color such as `red`.
    Malformed,
    /// The version of BCF does not allow the value here.
    NotAllowed,
    /// Another part of the document has the same identifier or path.
    Repeated,
    /// The value refers to a part that the document does not have.
    Unresolved,
    /// The new version does not have the field, so the value was left out.
    LeftOut,
    /// The new version needs another value for the same meaning.
    Replaced,
    /// The new version needs a value where the old one has none.
    Added,
}

impl NoticeKind {
    /// Returns the name of the kind, e.g. `not allowed`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Malformed => "malformed",
            Self::NotAllowed => "not allowed",
            Self::Repeated => "repeated",
            Self::Unresolved => "unresolved",
            Self::LeftOut => "left out",
            Self::Replaced => "replaced",
            Self::Added => "added",
        }
    }
}

impl fmt::Display for NoticeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.text)
    }
}

impl Document {
    /// Returns what is missing or wrong in the document, by the schemas of its version and by the
    /// documentation of BCF.
    ///
    /// Notices that prevent writing are about files that would not be valid. All others are only
    /// for information.
    ///
    /// The library does not know the models, so it says nothing about GUIDs of components that do
    /// not exist there. It also does not check whether topics only use the types, statuses and
    /// other values of the [`extensions`](Self::extensions).
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::model::{Topic, Version};
    /// use bimrails_bcf::Document;
    ///
    /// let mut document = Document::new(Version::V2_1);
    /// document.topics.push(Topic {
    ///     title: Some("Wall is too thin".to_owned()),
    ///     creation_author: Some("anna@example.com".to_owned()),
    ///     ..Topic::default()
    /// });
    /// let notices = document.notices();
    /// let notices: Vec<_> = notices.iter().map(ToString::to_string).collect();
    /// assert_eq!(notices, ["topics[0].guid: missing", "topics[0].creation_date: missing"]);
    /// ```
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        let mut search = Search {
            document: self,
            notices: Vec::new(),
        };
        search.node(self, &Path::Document);
        search.identifiers();
        search.files();
        search.notices
    }
}

/// The notices found so far.
struct Search<'a> {
    document: &'a Document,
    notices: Vec<Notice>,
}

impl Search<'_> {
    fn node(&mut self, node: &dyn Node, path: &Path<'_>) {
        let present = present(node);
        let cx = &Cx {
            version: self.document.version,
            fields: &present,
        };
        for (member, slot) in node.parts() {
            let path = &path.of_member(member);
            let values = filled(slot);
            if values.is_empty() {
                if let Some(clause) = holds(member.required, cx) {
                    let is_written = holds(member.blank, cx).is_some();
                    self.add(path, NoticeKind::Missing, !is_written, missing(clause));
                }
            } else if let Some(clause) = holds(member.forbidden, cx) {
                self.add(path, NoticeKind::NotAllowed, true, not_allowed(clause));
            } else {
                for (number, value) in values {
                    let path = &path.of_value(member, number);
                    match value.leaf() {
                        Some(Leaf::Text(text)) => self.text(text, member, path, cx),
                        Some(Leaf::Number(number)) => self.number(number, member, path, cx),
                        Some(_) => {}
                        None => self.node(value, path),
                    }
                }
            }
        }
        let own: &dyn Any = node;
        if let Some(viewpoint) = own.downcast_ref::<Viewpoint>() {
            self.image(viewpoint.snapshot.as_ref(), &Path::Field(path, "snapshot"));
        } else if let Some(bitmap) = own.downcast_ref::<Bitmap>() {
            // Its file names the type of the image, so another one would not be valid.
            self.image(bitmap.image.as_ref(), &Path::Field(path, "image"));
        }
    }

    fn text(&mut self, text: &str, member: &Member, path: &Path<'_>, cx: &Cx<'_>) {
        if let Some(text) = wrong_char(text) {
            self.add(path, NoticeKind::Malformed, true, text);
        } else if let Some(format) = rules::value(member.format, cx)
            && !format.fits(&format.tidy(text))
        {
            let text = format!("must be {}", format.name());
            self.add(path, NoticeKind::Malformed, true, text);
        }
    }

    fn number(&mut self, number: Number, member: &Member, path: &Path<'_>, cx: &Cx<'_>) {
        let range = rules::value(member.range, cx);
        let text = match range {
            Some(range) if !range.contains(number.get()) => format!("must be {}", range.name()),
            _ if !number.get().is_finite() => "must be a finite number".to_owned(),
            _ => return,
        };
        self.add(path, NoticeKind::Malformed, true, text);
    }

    fn image(&mut self, image: Option<&Data>, path: &Path<'_>) {
        if image.is_some_and(|it| !it.is_empty() && image_type(it).is_none()) {
            let is_bitmap = matches!(path, Path::Field(_, "image"));
            let text = "must be an image as PNG or JPEG";
            self.add(path, NoticeKind::Malformed, is_bitmap, text);
        }
    }

    /// Finds identifiers that occur twice, and those that no part has.
    fn identifiers(&mut self) {
        let document = self.document;
        let topics = document.topics.iter().map(|it| &it.guid);
        self.repeated(topics, &Path::Field(&Path::Document, "topics"), true);
        let documents = Path::Field(&Path::Document, "documents");
        let own = document.documents.iter().map(|it| &it.guid);
        let own = self.repeated(own, &documents, true);
        for (number, topic) in document.topics.iter().enumerate() {
            let path = &Path::Field(&Path::Document, "topics");
            let path = &Path::Number(path, number);
            self.topic(topic, path, &own);
        }
    }

    fn topic(&mut self, topic: &Topic, path: &Path<'_>, documents: &HashSet<String>) {
        let comments = &Path::Field(path, "comments");
        let own = topic.comments.iter().map(|it| &it.guid);
        self.repeated(own, comments, false);
        let own = topic.viewpoints.iter().map(|it| &it.guid);
        let viewpoints = self.repeated(own, &Path::Field(path, "viewpoints"), false);
        for (number, Comment { viewpoint_guid, .. }) in topic.comments.iter().enumerate() {
            let path = &Path::Number(comments, number);
            let path = &Path::Field(path, "viewpoint_guid");
            let text = "the topic has no viewpoint with this GUID";
            self.resolved(viewpoint_guid.as_ref(), &viewpoints, path, text);
        }
        let references = &Path::Field(path, "document_references");
        for (number, reference) in topic.document_references.iter().enumerate() {
            let path = &Path::Number(references, number);
            let path = &Path::Field(path, "document_guid");
            let text = "the document has no file with this GUID";
            self.resolved(reference.document_guid.as_ref(), documents, path, text);
        }
    }

    /// Finds the values at `path` that have the GUID of an earlier one. Returns all GUIDs.
    fn repeated<'g>(
        &mut self,
        guids: impl Iterator<Item = &'g Option<String>>,
        path: &Path<'_>,
        prevents_writing: bool,
    ) -> HashSet<String> {
        let mut first = HashMap::new();
        for (number, guid) in guids.enumerate() {
            let Some(guid) = guid.as_deref().filter(|it| !it.trim().is_empty()) else {
                continue;
            };
            let guid = Format::Guid.tidy(guid);
            if let Some(first) = first.get(&guid) {
                let text = format!("{path}[{first}] has the same GUID");
                let path = &Path::Number(path, number);
                let path = &Path::Field(path, "guid");
                self.add(path, NoticeKind::Repeated, prevents_writing, text);
            } else {
                first.insert(guid, number);
            }
        }
        first.into_keys().collect()
    }

    fn resolved(
        &mut self,
        guid: Option<&String>,
        known: &HashSet<String>,
        path: &Path<'_>,
        text: &str,
    ) {
        if guid.is_some_and(|it| !it.trim().is_empty() && !known.contains(&Format::Guid.tidy(it))) {
            self.add(path, NoticeKind::Unresolved, false, text);
        }
    }

    /// Finds files whose path another file or folder has, or one that `to_bcf` writes itself.
    fn files(&mut self) {
        let document = self.document;
        let topics = document.topics.iter().filter_map(|it| it.guid.as_deref());
        let topics: HashSet<_> = topics.map(|it| Format::Guid.tidy(it)).collect();
        let is_reserved = |path: &str| match path.split('/').collect::<Vec<_>>()[..] {
            [.., "markup.bcf"] => true,
            // BCF 3.0 has the file `extensions.xml` instead, which is always written.
            ["extensions.xsd"] => document.version == Version::V2_1,
            ["documents"] => !document.documents.is_empty(),
            ["documents", guid, ..] if is_guid(guid) => true,
            [folder, ..] if topics.contains(folder) => true,
            [name] => RESERVED.contains(&name),
            _ => false,
        };
        let path = &Path::Field(&Path::Document, "files");
        self.paths(&document.files, path, is_reserved);
        for (number, topic) in document.topics.iter().enumerate() {
            let path = &Path::Field(&Path::Document, "topics");
            let path = &Path::Number(path, number);
            let is_reserved = |path: &str| match path.rsplit_once('/') {
                Some((_, name)) => name == "markup.bcf",
                None => path == "markup.bcf" || path.strip_suffix(".bcfv").is_some(),
            };
            self.paths(&topic.files, &Path::Field(path, "files"), is_reserved);
        }
    }

    fn paths(
        &mut self,
        files: &[ArchiveFile],
        path: &Path<'_>,
        is_reserved: impl Fn(&str) -> bool,
    ) {
        // Upper and lower case do not matter on many computers.
        let paths = files.iter().enumerate().filter_map(|(number, file)| {
            let own = file.path.as_deref()?.trim().to_lowercase();
            (!own.is_empty()).then_some((number, own))
        });
        let paths: Vec<_> = paths.collect();
        let mut folders = HashMap::new();
        for (number, own) in &paths {
            for (end, _) in own.match_indices('/') {
                folders.entry(own[..end].to_owned()).or_insert(*number);
            }
        }
        let mut first = HashMap::new();
        for (number, own) in paths {
            let field = &Path::Number(path, number);
            let field = &Path::Field(field, "path");
            if is_reserved(&own) {
                let text = "BCF uses this path for another part of the document";
                self.add(field, NoticeKind::NotAllowed, true, text);
            } else if let Some(first) = first.get(&own) {
                let text = format!("{path}[{first}] has the same path");
                self.add(field, NoticeKind::Repeated, true, text);
            } else if let Some(inner) = folders.get(&own) {
                let text = format!("{path}[{inner}] has a folder with the same path");
                self.add(field, NoticeKind::Repeated, true, text);
            } else {
                first.insert(own, number);
            }
        }
    }

    fn add(
        &mut self,
        path: &Path<'_>,
        kind: NoticeKind,
        prevents_writing: bool,
        text: impl Into<String>,
    ) {
        self.notices.push(Notice {
            path: path.to_string(),
            kind,
            prevents_writing,
            text: text.into(),
        });
    }
}

/// The files outside of folders that `to_bcf` writes, or that another version has.
const RESERVED: [&str; 4] = [
    "bcf.version",
    "documents.xml",
    "extensions.xml",
    "project.bcfp",
];

/// Why a field is required, if it is not always.
fn missing(clause: &Clause) -> String {
    let version = clause.version.map(|it| format!("BCF {it} requires it"));
    let fields = condition(clause);
    match (version, fields) {
        (None, None) => "missing".to_owned(),
        (Some(reason), None) | (None, Some(reason)) => format!("missing, because {reason}"),
        (Some(version), Some(fields)) => format!("missing, because {version} if {fields}"),
    }
}

/// Why a field is not allowed.
fn not_allowed(clause: &Clause) -> String {
    let version = clause
        .version
        .map(|it| format!("BCF {it} does not have it"));
    let reasons: Vec<_> = version.into_iter().chain(condition(clause)).collect();
    format!("not allowed, because {}", reasons.join(" if "))
}

/// What a clause says about other fields.
fn condition(clause: &Clause) -> Option<String> {
    let present = clause.present.iter().map(|it| format!("there is a `{it}`"));
    let absent = clause.absent.iter().map(|it| format!("there is no `{it}`"));
    let reasons: Vec<_> = present.chain(absent).collect();
    (!reasons.is_empty()).then(|| reasons.join(" and "))
}
