//! Reads, edits and writes BCF (BIM Collaboration Format), the format of buildingSMART for
//! issues in IFC models.
//!
//! [`Document::from_bcf`] reads a file and [`Document::to_bcf`] writes it. The types are in the
//! module [`model`]. The library writes BCF 2.1 and 3.0, and also reads BCF 2.0.
//!
//! [`Resource::to_json`] and [`Resource::from_json`] exchange single parts of a document, such as
//! a topic, in the form of the BCF API. The library does not connect to servers.
//!
//! [`Document::notices`] says what is missing or wrong. The library does not read IFC files.
//!
//! # Examples
//!
//! Reporting a clash of two components:
//!
//! ```
//! use bimrails_bcf::model::{Component, Topic, Version, Viewpoint, Visibility};
//! use bimrails_bcf::{Document, Error};
//!
//! fn main() -> Result<(), Error> {
//!     let component = |guid: &str| Component {
//!         ifc_guid: Some(guid.to_owned()),
//!         ..Component::default()
//!     };
//!     let viewpoint = Viewpoint {
//!         guid: Some("5b0f0a3c-6f0f-4c0e-8f5b-0d1b7ad2a111".to_owned()),
//!         selection: vec![
//!             component("2O2Fr$t4X7Zf8NOew3FNr2"),
//!             component("1hOSvn6df7F8_7GcBWlRGQ"),
//!         ],
//!         visibility: Some(Visibility {
//!             default_visibility: Some(true),
//!             ..Visibility::default()
//!         }),
//!         ..Viewpoint::default()
//!     };
//!     let topic = Topic {
//!         guid: Some("0b9c2f5e-3d0f-4c57-a6d5-6a2a3a5f8c11".to_owned()),
//!         topic_type: Some("Clash".to_owned()),
//!         title: Some("Duct runs through a beam".to_owned()),
//!         creation_date: Some("2026-12-31T09:30:00+01:00".parse()?),
//!         creation_author: Some("anna@example.com".to_owned()),
//!         viewpoints: vec![viewpoint],
//!         ..Topic::default()
//!     };
//!     let mut document = Document::new(Version::V2_1);
//!     document.topics.push(topic);
//!     assert!(document.notices().is_empty());
//!
//!     assert_eq!(Document::from_bcf(document.to_bcf()?)?, document);
//!     Ok(())
//! }
//! ```

#![forbid(unsafe_code)]

// Which module does what: see `docs/architecture.md`.

mod archive;
mod compare;
mod convert;
mod data;
mod date_time;
mod error;
mod format;
mod json;
mod merge;
pub mod model;
mod node;
mod notices;
mod number;
mod rules;
mod xml;

pub use compare::{Difference, DifferenceKind};
pub use data::Data;
pub use date_time::DateTime;
pub use error::Error;
pub use json::Resource;
pub use model::{Document, Version};
pub use node::{Part, edit, find_all};
pub use notices::{Notice, NoticeKind};
pub use number::Number;
