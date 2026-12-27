//! The types of the model.
//!
//! The types follow the meaning of the data, not the structure of the files. Each meaning has one
//! type and one place for all versions of BCF, and the images and documents of an archive are in
//! the fields that they belong to.
//!
//! What a version does not allow is kept as it was read, and
//! [`Document::notices`](crate::Document::notices) finds it. That is why required data is
//! `Option`, and why numbers and dates are `String`. The types and statuses of topics are texts,
//! because each project has its own.

// The crate `bimrails-bcf-derive` explains the `bcf` annotations.

mod document;
mod topic;
mod viewpoint;

pub use document::*;
pub use topic::*;
pub use viewpoint::*;
