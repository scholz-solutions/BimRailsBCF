use bimrails_bcf_derive::Bcf;

use super::{ArchiveFile, Viewpoint};

/// One issue about the models of a project, e.g. a clash, a question or a request.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct Topic {
    /// Identifier of the topic. No other topic of the document may have it.
    #[bcf(path = "Topic/@Guid", format = "guid", required)]
    pub guid: Option<String>,
    /// Number that a server gave the topic, for people.
    #[bcf(path = "Topic/@ServerAssignedId", forbidden = "2.1")]
    pub server_assigned_id: Option<String>,
    /// The type, e.g. `Clash`. [`Extensions`](super::Extensions) lists those of the project.
    #[bcf(path = "Topic/@TopicType", required = "3.0")]
    pub topic_type: Option<String>,
    /// The status, e.g. `Open`.
    #[bcf(path = "Topic/@TopicStatus", required = "3.0")]
    pub topic_status: Option<String>,
    /// Addresses of the topic elsewhere, e.g. in the system that it comes from.
    #[bcf(path = "2.1: Topic/ReferenceLink | Topic/ReferenceLinks/ReferenceLink")]
    pub reference_links: Vec<String>,
    /// The title.
    #[bcf(path = "Topic/Title", required, blank = "2.1")]
    pub title: Option<String>,
    /// The priority, e.g. `High`.
    #[bcf(path = "Topic/Priority")]
    pub priority: Option<String>,
    /// Number for sorting the topics.
    #[bcf(path = "Topic/Index", format = "integer")]
    pub index: Option<String>,
    /// Labels for grouping topics, e.g. `Architecture`.
    #[bcf(path = "2.1: Topic/Labels | Topic/Labels/Label")]
    pub labels: Vec<String>,
    /// When the topic was created, e.g. `2026-12-31T09:30:00+01:00`. Without a time zone, it is
    /// UTC.
    #[bcf(path = "Topic/CreationDate", format = "date_time", required)]
    pub creation_date: Option<String>,
    /// Who created the topic, usually an email address.
    #[bcf(path = "Topic/CreationAuthor", required, blank = "2.1")]
    pub creation_author: Option<String>,
    /// When the topic was changed for the last time.
    #[bcf(path = "Topic/ModifiedDate", format = "date_time")]
    pub modified_date: Option<String>,
    /// Who changed it.
    #[bcf(path = "Topic/ModifiedAuthor")]
    pub modified_author: Option<String>,
    /// Until when the topic has to be resolved.
    #[bcf(path = "Topic/DueDate", format = "date_time")]
    pub due_date: Option<String>,
    /// Who has to resolve it, usually an email address.
    #[bcf(path = "Topic/AssignedTo")]
    pub assigned_to: Option<String>,
    /// The stage of the project that the topic belongs to.
    #[bcf(path = "Topic/Stage")]
    pub stage: Option<String>,
    /// What the topic is about.
    #[bcf(path = "Topic/Description")]
    pub description: Option<String>,
    /// Data for programs about the topic.
    #[bcf(path = "Topic/BimSnippet")]
    pub bim_snippet: Option<BimSnippet>,
    /// The models that the topic is about.
    #[bcf(path = "2.1: Header/File | Header/Files/File", json = "")]
    pub model_files: Vec<ModelFile>,
    /// Documents about the topic.
    #[bcf(
        path = "2.1: Topic/DocumentReference | Topic/DocumentReferences/DocumentReference",
        json = ""
    )]
    pub document_references: Vec<DocumentReference>,
    /// Identifiers of related topics. These can be missing in the document.
    #[bcf(
        path = "2.1: Topic/RelatedTopic/@Guid | Topic/RelatedTopics/RelatedTopic/@Guid",
        json = "",
        format = "guid"
    )]
    pub related_topics: Vec<String>,
    /// The comments.
    #[bcf(path = "2.1: Comment | Topic/Comments/Comment", json = "")]
    pub comments: Vec<Comment>,
    /// The viewpoints.
    #[bcf(path = "2.1: Viewpoints | Topic/Viewpoints/ViewPoint", json = "")]
    pub viewpoints: Vec<Viewpoint>,
    /// All other files in the folder of the topic, e.g. that of the BIM snippet.
    #[bcf(path = "File", json = "")]
    pub files: Vec<ArchiveFile>,
}

/// Data for programs, e.g. a part of an IFC model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct BimSnippet {
    /// The type, e.g. `.ifc`. [`Extensions`](super::Extensions) lists those of the project.
    #[bcf(path = "@SnippetType", required, blank = "2.1")]
    pub snippet_type: Option<String>,
    /// Whether the data is outside of the archive; `false` if missing.
    #[bcf(path = "2.1: @isExternal | @IsExternal")]
    pub is_external: Option<bool>,
    /// Address of the data, or the path of the file in the archive, starting in the folder of the
    /// topic.
    #[bcf(path = "Reference", required, blank = "2.1")]
    pub reference: Option<String>,
    /// Address of the schema of the data.
    #[bcf(path = "ReferenceSchema", required, blank = "2.1")]
    pub reference_schema: Option<String>,
}

/// An IFC model that a topic is about.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct ModelFile {
    /// IFC GUID of the project in the model.
    #[bcf(path = "@IfcProject", format = "ifc_guid")]
    pub ifc_project: Option<String>,
    /// IFC GUID of the part of the building that the model contains, e.g. a storey.
    #[bcf(path = "@IfcSpatialStructureElement", format = "ifc_guid")]
    pub ifc_spatial_structure_element: Option<String>,
    /// Whether the model is outside of the archive; `true` if missing.
    #[bcf(path = "2.1: @isExternal | @IsExternal", json = "")]
    pub is_external: Option<bool>,
    /// The name of the file, e.g. `walls.ifc`.
    #[bcf(path = "Filename")]
    pub filename: Option<String>,
    /// When the file was made.
    #[bcf(path = "Date", format = "date_time")]
    pub date: Option<String>,
    /// Address of the file, or its path in the archive, starting in the folder of the topic.
    #[bcf(path = "Reference")]
    pub reference: Option<String>,
}

/// A reference to a document, either to one in the archive or to an address.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct DocumentReference {
    /// Identifier of the reference.
    #[bcf(path = "@Guid", format = "guid", required = "3.0")]
    pub guid: Option<String>,
    /// Identifier of one of the [`documents`](super::Document::documents).
    #[bcf(
        path = "DocumentGuid",
        format = "guid",
        required = "3.0 !+url",
        forbidden = "+url"
    )]
    pub document_guid: Option<String>,
    /// Address of a document outside of the archive.
    #[bcf(path = "Url")]
    pub url: Option<String>,
    /// What the document is about.
    #[bcf(path = "Description")]
    pub description: Option<String>,
}

/// A comment on a topic or on one of its viewpoints.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct Comment {
    /// Identifier of the comment.
    #[bcf(path = "@Guid", format = "guid", required)]
    pub guid: Option<String>,
    /// When it was written, e.g. `2026-12-31T09:30:00+01:00`. Without a time zone, it is UTC.
    #[bcf(path = "Date", format = "date_time", required)]
    pub date: Option<String>,
    /// Who wrote it, usually an email address.
    #[bcf(path = "Author", required, blank = "2.1")]
    pub author: Option<String>,
    /// The text. Only a comment with a viewpoint can do without it.
    #[bcf(path = "Comment", required = "!+viewpoint_guid", blank = "2.1")]
    pub comment: Option<String>,
    /// Identifier of the viewpoint of the topic that the comment is about.
    #[bcf(path = "Viewpoint/@Guid", format = "guid")]
    pub viewpoint_guid: Option<String>,
    /// When the comment was changed for the last time.
    #[bcf(path = "ModifiedDate", format = "date_time")]
    pub modified_date: Option<String>,
    /// Who changed it.
    #[bcf(path = "ModifiedAuthor")]
    pub modified_author: Option<String>,
}
