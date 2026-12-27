//! Reading and writing the XML of BCF.
//!
//! `#[derive(Bcf)]` turns the annotations of each type into a table of
//! [`Binding`](binding::Binding)s, and [`read`] and [`mod@write`] interpret these tables. The
//! parts of a document that are files of their own in an archive are elements of one tree here,
//! which the module `archive` puts together and takes apart.

pub(crate) mod binding;
pub(crate) mod read;
pub(crate) mod tree;
pub(crate) mod write;
