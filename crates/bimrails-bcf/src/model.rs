//! The types of the model.
//!
//! The types follow the meaning of the data, not the structure of the files. Each meaning has one
//! type and one place for all versions of BCF, and the images and documents of an archive are in
//! the fields that they belong to.
//!
//! Texts and numbers that a version does not allow are kept as they were read, and
//! [`Document::notices`](crate::Document::notices) finds them. Required data is `Option`,
//! because it can be missing. The types and statuses of topics are texts, because each project
//! has its own.

// The crate `bimrails-bcf-derive` explains the `bcf` annotations.

mod document;
mod topic;
mod viewpoint;

pub use document::*;
pub use topic::*;
pub use viewpoint::*;
