//! The methods of the classes `Document` and `Notice`. Those of `Document` release the GIL, so
//! that other Python threads can run.

use bimrails_bcf::Document;
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;
use pyo3::types::PyBytes;

use crate::bridge::{Tuple, error};
use crate::model::{PyDocument, PyNotice};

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
    /// Texts are kept as they are, even if BCF does not allow them. Only GUIDs, dates, colors and
    /// integers get the form that BCF asks for if their meaning is clear, e.g. a GUID in upper
    /// case, and white space around numbers, GUIDs and dates is left out. What should be `true` or `false` counts as missing if it is anything else.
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
    /// reads the same document again, except for texts that are blank or get another form, as
    /// described there.
    ///
    /// The XML follows Canonical XML 1.0, which is always in UTF-8. The same document always
    /// results in the same bytes. The names of the files in the archive are made from the GUIDs.
    /// In BCF 2.1, the files of the first viewpoint of a topic are called `viewpoint.bcfv` and
    /// `snapshot.png`, because some programs only read these.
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
}

#[pymethods]
impl PyNotice {
    fn __str__(&self) -> String {
        self.0.to_string()
    }
}
