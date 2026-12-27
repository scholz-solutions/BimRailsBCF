use bimrails_bcf_derive::Bcf;

use super::Topic;
use crate::Data;
use crate::node::{self, Part};

/// The content of a BCF file: topics about the models of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Bcf)]
pub struct Document {
    /// The version of BCF that the document is written in. To convert a document, change it;
    /// [`notices`](Self::notices) then says what the other version does not allow or needs.
    #[bcf(path = "Version/@VersionId", json = "")]
    pub version: Version,
    /// The project that the topics belong to.
    #[bcf(
        path = "2.1: ProjectExtension/Project | ProjectInfo/Project",
        json = ""
    )]
    pub project: Option<Project>,
    /// The values that the project offers for certain fields.
    #[bcf(path = "Extensions", json = "")]
    pub extensions: Extensions,
    /// The topics.
    #[bcf(path = "Markup", json = "")]
    pub topics: Vec<Topic>,
    /// The documents that topics refer to.
    #[bcf(path = "DocumentInfo/Documents/Document", json = "")]
    pub documents: Vec<DocumentFile>,
    /// All other files outside of the folders of the topics, e.g. IFC models.
    #[bcf(path = "File", json = "")]
    pub files: Vec<ArchiveFile>,
}

/// Version of the BCF standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Bcf)]
pub enum Version {
    /// BCF 2.1.
    #[bcf(value = "2.1")]
    V2_1,
    /// BCF 3.0.
    #[default]
    #[bcf(value = "3.0")]
    V3_0,
}

/// A project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct Project {
    /// Identifier of the project.
    #[bcf(path = "@ProjectId", required, blank = "2.1")]
    pub project_id: Option<String>,
    /// The name.
    #[bcf(path = "Name")]
    pub name: Option<String>,
}

/// The values that a project offers for certain fields of its topics.
///
/// The library does not check whether the topics use them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct Extensions {
    /// Types of topics, e.g. `Clash`.
    #[bcf(path = "TopicTypes/TopicType", json = "topic_type[]")]
    pub topic_types: Vec<String>,
    /// Statuses of topics, e.g. `Open`.
    #[bcf(path = "TopicStatuses/TopicStatus", json = "topic_status[]")]
    pub topic_statuses: Vec<String>,
    /// Priorities of topics, e.g. `High`.
    #[bcf(path = "Priorities/Priority", json = "priority[]")]
    pub priorities: Vec<String>,
    /// Labels of topics, e.g. `Architecture`.
    #[bcf(path = "TopicLabels/TopicLabel", json = "topic_label[]")]
    pub topic_labels: Vec<String>,
    /// The people who work on the project, usually their email addresses.
    #[bcf(path = "Users/User", json = "users[]")]
    pub users: Vec<String>,
    /// Types of BIM snippets, e.g. `.ifc`.
    #[bcf(path = "SnippetTypes/SnippetType", json = "snippet_type[]")]
    pub snippet_types: Vec<String>,
    /// Stages of the project, e.g. `Preliminary Planning End`.
    #[bcf(path = "Stages/Stage", json = "stage[]")]
    pub stages: Vec<String>,
}

/// A document in the archive that a [`DocumentReference`](super::DocumentReference) can name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct DocumentFile {
    /// Identifier of the document.
    #[bcf(path = "@Guid", format = "guid", required)]
    pub guid: Option<String>,
    /// The name of the file, e.g. `ground-floor.pdf`. BCF 3.0 allows any text here, so check it
    /// before you use it as a path.
    #[bcf(path = "Filename", format = "2.1: file_name", required = "3.0")]
    pub filename: Option<String>,
    /// What the document is about.
    #[bcf(path = "Description", json = "", forbidden = "2.1")]
    pub description: Option<String>,
    /// The content of the file.
    #[bcf(path = "Content", json = "", required, blank = "2.1 | 3.0")]
    pub content: Option<Data>,
}

/// A file in the archive that BCF has no field for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct ArchiveFile {
    /// The path of the file with `/` between the folders, e.g. `models/walls.ifc`. For the file
    /// of a topic, it starts in the folder of the topic.
    #[bcf(path = "@Path", json = "", format = "path", required)]
    pub path: Option<String>,
    /// The content of the file; empty if missing.
    #[bcf(path = "Content", json = "")]
    pub content: Option<Data>,
}

impl Document {
    /// Creates a document without topics.
    #[must_use]
    pub fn new(version: Version) -> Self {
        Self {
            version,
            project: None,
            extensions: Extensions::default(),
            topics: Vec::new(),
            documents: Vec::new(),
            files: Vec::new(),
        }
    }

    /// Changes every value of type `T` in the document, at any depth.
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::Document;
    /// use bimrails_bcf::model::Topic;
    ///
    /// fn assign(document: &mut Document, person: &str) {
    ///     document.edit(|topic: &mut Topic| {
    ///         topic.assigned_to.get_or_insert_with(|| person.to_owned());
    ///     });
    /// }
    /// ```
    pub fn edit<T: Part>(&mut self, change: impl FnMut(&mut T)) {
        node::edit(self, change);
    }

    /// Returns all values of type `T` in the document, at any depth.
    ///
    /// # Examples
    ///
    /// ```
    /// use bimrails_bcf::Document;
    /// use bimrails_bcf::model::Component;
    ///
    /// fn ifc_guids(document: &Document) -> Vec<&str> {
    ///     let components = document.find_all::<Component>().into_iter();
    ///     components.filter_map(|it| it.ifc_guid.as_deref()).collect()
    /// }
    /// ```
    #[must_use]
    pub fn find_all<T: Part>(&self) -> Vec<&T> {
        node::find_all(self)
    }
}
