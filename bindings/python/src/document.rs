//! The methods of the classes `Document`, `Notice` and `Difference`. Those of `Document` release
//! the GIL, so that other Python threads can run.

use bimrails_bcf::{Document, Version};
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::PyBytes;

use crate::bridge::{Name, Tuple, error};
use crate::model::{PyDifference, PyDocument, PyNotice};

#[pymethods]
impl PyDocument {
    /// Reads a BCF file of BCF 2.0, 2.1 or 3.0.
    ///
    /// The document of a file of BCF 2.0 has the version 2.1.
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
    /// Files that BCF has no field for are kept in `files` and `Topic.files`. If an XML file names
    /// a file that the archive does not have, the name is lost, except for those that are fields
    /// of the model.
    ///
    /// Errors in the XML are not repaired. The parser tolerates a few, e.g. a lone `&` in a text.
    ///
    /// Args:
    ///     data: The bytes of the file, which is a ZIP archive.
    ///
    /// Raises:
    ///     Error: The data is not a ZIP archive, is encrypted or damaged, is no BCF, or has
    ///         another version. One of its XML files is truncated, is not correct XML, is nested
    ///         too deeply or has another root element than BCF asks for. The files together have
    ///         more than 1 GiB, or their XML more than 5 million elements and attributes.
    #[staticmethod]
    fn from_bcf(py: Python<'_>, data: PyBackedBytes) -> PyResult<Self> {
        let document = py.detach(|| Document::from_bcf(data));
        document.map(Self).map_err(error)
    }

    /// Writes the document as a BCF file of its version.
    ///
    /// The XML in it is valid by the schemas of BCF. `notices` says what prevents that. `from_bcf`
    /// reads the same document again, except that blank texts are missing and some texts get the
    /// form that BCF asks for, e.g. a GUID in upper case.
    ///
    /// The XML follows Canonical XML 1.0, which is always in UTF-8. The same document always
    /// results in the same bytes. The names of the files in the archive are made from the GUIDs.
    /// In BCF 2.1, the files of the first viewpoint of a topic are called `viewpoint.bcfv` and
    /// `snapshot.png`, or `snapshot.jpg` for a JPEG, because some programs only read these.
    ///
    /// Raises:
    ///     Error: One of the notices prevents writing. The error is the first of them.
    fn to_bcf<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let data = py.detach(|| self.0.to_bcf()).map_err(error)?;
        Ok(PyBytes::new(py, &data))
    }

    /// Returns what is missing or wrong in the document, by the schemas of its version and by the
    /// documentation of BCF.
    ///
    /// Notices that prevent writing are about files that would not be valid. All others are only
    /// for information.
    ///
    /// The library does not know the models, so it says nothing about GUIDs of components that do
    /// not exist there. It also does not check whether topics only use the types, statuses and
    /// other values of the `extensions`.
    fn notices(&self, py: Python<'_>) -> Tuple<PyNotice> {
        let notices = py.detach(|| self.0.notices());
        Tuple(notices.into_iter().map(PyNotice).collect())
    }

    /// Converts the document to another version.
    ///
    /// - Values that BCF 2.1 does not have are left out: the numbers that a server gave the
    ///   topics, the descriptions of documents and the aspect ratios of cameras.
    /// - The angle of a camera is the vertical one in BCF 3.0 and the horizontal one in BCF 2.1.
    ///   It is calculated from the aspect ratio.
    /// - A camera from BCF 2.1 gets the aspect ratio 1.0, as the documentation of BCF 3.0
    ///   prescribes.
    /// - The name of a document loses the white space around it in BCF 2.1, where it is the name
    ///   of a file in the archive.
    ///
    /// Some content is only written differently in the other version. This is not reported. It
    /// includes a missing `default_visibility`, which means `false` in BCF 3.0 and nothing in BCF
    /// 2.1, so `false` is added there.
    ///
    /// No other values are made up. If the version requires more, e.g. the type and the status of
    /// a topic in BCF 3.0, or allows less, e.g. only angles from 45 to 60 degrees in BCF 2.1,
    /// `notices` says so, and the caller has to change the document.
    ///
    /// Args:
    ///     version: The new version.
    ///
    /// Returns:
    ///     The new document, and what is different in it. The paths are the same in the old and
    ///     the new document.
    fn convert(&self, py: Python<'_>, version: Name<Version>) -> (Self, Tuple<PyNotice>) {
        let (document, changes) = py.detach(|| {
            let mut document = self.0.clone();
            let changes = document.convert(version.0);
            (document, changes)
        });
        let changes = changes.into_iter().map(PyNotice).collect();
        (Self(document), Tuple(changes))
    }

    /// Returns what is different in a newer document.
    ///
    /// Topics and other parts with a GUID are compared with the part that has the same GUID, and
    /// files with the one that has the same path, apart from upper and lower case. In all other
    /// lists, a value is either the same or it was added or removed. The order of a list does not
    /// count, and neither does the time zone in which a date is written.
    ///
    /// If the documents have different versions, `convert` one of them first. Otherwise, values
    /// that only one of the versions has are reported too.
    ///
    /// Args:
    ///     new: The newer document.
    fn compare(&self, py: Python<'_>, new: &Self) -> Tuple<PyDifference> {
        let differences = py.detach(|| self.0.compare(&new.0));
        Tuple(differences.into_iter().map(PyDifference).collect())
    }

    /// Adds what another document has.
    ///
    /// Use it if several people have worked on their own copy of a file. Topics, comments and
    /// other parts belong together if they have the same GUID, and files if they have the same
    /// path.
    ///
    /// - Parts, labels and other values that only one of the documents has are kept.
    /// - If a field has different values, that of the topic or comment which was changed last
    ///   counts. Otherwise, and for everything outside of topics, that of this document counts.
    /// - Viewpoints, BIM snippets, documents and files are not mixed: one of them counts as a
    ///   whole. For viewpoints, it is always that of this document, because nobody may change
    ///   one that others have.
    ///
    /// Nobody can tell from two documents whether a person has deleted something or never had
    /// it. It is therefore kept. Two files can both stay although an archive cannot contain both,
    /// e.g. `plans` and `plans/a.pdf`. `notices` reports this.
    ///
    /// Args:
    ///     other: The other document.
    ///
    /// Returns:
    ///     The new document, and the conflicts. A conflict is a difference from the value that
    ///     was left out to the one that counts. Its path is that in the new document, except for
    ///     the index of a value that was left out of a list. The new values of `modified_date` and
    ///     `modified_author` are no conflicts.
    ///
    /// Raises:
    ///     Error: The documents have different versions. `convert` one of them first.
    fn merge(&self, py: Python<'_>, other: &Self) -> PyResult<(Self, Tuple<PyDifference>)> {
        let merged = py.detach(|| {
            let mut document = self.0.clone();
            let conflicts = document.merge(other.0.clone())?;
            Ok((document, conflicts))
        });
        let (document, conflicts) = merged.map_err(error)?;
        let conflicts = conflicts.into_iter().map(PyDifference).collect();
        Ok((Self(document), Tuple(conflicts)))
    }
}

#[pymethods]
impl PyDifference {
    fn __str__(&self) -> String {
        self.0.to_string()
    }
}

#[pymethods]
impl PyNotice {
    fn __str__(&self) -> String {
        self.0.to_string()
    }
}
