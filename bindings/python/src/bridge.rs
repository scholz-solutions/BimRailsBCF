//! Converts the values of the model to Python and back.

use bimrails_bcf::{Data, DateTime, Number, Part, edit, find_all};
use pyo3::IntoPyObjectExt;
use pyo3::conversion::FromPyObjectOwned;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::pybacked::{PyBackedBytes, PyBackedStr};
use pyo3::types::{PyBytes, PyDateTime, PyDict, PyString, PyTuple, PyTzInfo};

// It is defined in Python, because the stubs would not contain an exception from here.
pyo3::import_exception!(bimrails_bcf, Error);

/// A type of the model with its counterpart in Python.
pub trait Bridge: Sized {
    type Object;

    fn to_python(self) -> Self::Object;
    fn from_python(value: Self::Object) -> Self;
}

impl Bridge for String {
    type Object = Self;

    fn to_python(self) -> Self {
        self
    }

    fn from_python(value: Self) -> Self {
        value
    }
}

impl Bridge for bool {
    type Object = Self;

    fn to_python(self) -> Self {
        self
    }

    fn from_python(value: Self) -> Self {
        value
    }
}

impl Bridge for i32 {
    type Object = Self;

    fn to_python(self) -> Self {
        self
    }

    fn from_python(value: Self) -> Self {
        value
    }
}

impl Bridge for Number {
    type Object = f64;

    fn to_python(self) -> f64 {
        self.get()
    }

    fn from_python(value: f64) -> Self {
        value.into()
    }
}

impl Bridge for DateTime {
    type Object = Moment;

    fn to_python(self) -> Moment {
        Moment(self)
    }

    fn from_python(value: Moment) -> Self {
        value.0
    }
}

/// A date and time, which is a `datetime` in Python.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Moment(DateTime);

impl<'py> IntoPyObject<'py> for Moment {
    type Target = PyDateTime;
    type Output = Bound<'py, PyDateTime>;
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const OUTPUT_TYPE: pyo3::inspect::PyStaticExpr = <PyDateTime as pyo3::PyTypeInfo>::TYPE_HINT;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        let class = py.get_type::<PyDateTime>();
        let object = class.call_method1("fromisoformat", (self.0.to_string(),))?;
        object.cast_into().map_err(Into::into)
    }
}

impl FromPyObject<'_, '_> for Moment {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = <PyDateTime as pyo3::PyTypeInfo>::TYPE_HINT;

    fn extract(object: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
        let own = object.cast::<PyDateTime>()?;
        let text = |own: &Bound<'_, PyAny>| own.call_method0("isoformat")?.extract::<String>();
        if let Ok(date) = text(&own)?.parse() {
            return Ok(Self(date));
        }
        // Its time zone has seconds or is more than 14 hours from UTC, which XML does not allow.
        let utc = own.call_method1("astimezone", (PyTzInfo::utc(object.py())?,))?;
        text(&utc)?.parse().map(Self).map_err(error)
    }
}

impl Bridge for Data {
    type Object = Bytes;

    fn to_python(self) -> Bytes {
        Bytes(self)
    }

    fn from_python(value: Bytes) -> Self {
        value.0
    }
}

/// The content of a file, which is `bytes` in Python.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Bytes(Data);

impl<'py> IntoPyObject<'py> for Bytes {
    type Target = PyBytes;
    type Output = Bound<'py, PyBytes>;
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const OUTPUT_TYPE: pyo3::inspect::PyStaticExpr = <PyBytes as pyo3::PyTypeInfo>::TYPE_HINT;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        Ok(PyBytes::new(py, &self.0))
    }
}

impl FromPyObject<'_, '_> for Bytes {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr =
        <PyBackedBytes as FromPyObject<'_, '_>>::INPUT_TYPE;

    fn extract(object: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
        let bytes: PyBackedBytes = object.extract()?;
        Ok(Self(Data::from(&*bytes)))
    }
}

/// A value of a list that the library defines, in Python a `str`. The type hint lists the texts.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name<T>(pub T);

/// A type with such a list, for which `build.rs` implements it.
pub trait Named: Copy + 'static {
    const ALL: &'static [Self];
    #[cfg(feature = "stubs")]
    const HINT: pyo3::inspect::PyStaticExpr;

    fn name(self) -> &'static str;
}

impl<'py, T: Named> IntoPyObject<'py> for Name<T> {
    type Target = PyString;
    type Output = Bound<'py, PyString>;
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const OUTPUT_TYPE: pyo3::inspect::PyStaticExpr = T::HINT;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        Ok(PyString::new(py, self.0.name()))
    }
}

impl<T: Named> FromPyObject<'_, '_> for Name<T> {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = T::HINT;

    fn extract(object: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
        let name: PyBackedStr = object.extract()?;
        let found = T::ALL.iter().find(|own| own.name() == &*name);
        found.map(|own| Self(*own)).ok_or_else(|| {
            let names: Vec<_> = T::ALL.iter().map(|own| own.name()).collect();
            let names = names.join("`, `");
            PyValueError::new_err(format!("`{}` must be one of `{names}`", &*name))
        })
    }
}

impl<T: Bridge> Bridge for Option<T> {
    type Object = Option<T::Object>;

    fn to_python(self) -> Self::Object {
        self.map(T::to_python)
    }

    fn from_python(value: Self::Object) -> Self {
        value.map(T::from_python)
    }
}

impl<T: Bridge> Bridge for Vec<T> {
    type Object = Tuple<T::Object>;

    fn to_python(self) -> Self::Object {
        Tuple(self.into_iter().map(T::to_python).collect())
    }

    fn from_python(value: Self::Object) -> Self {
        value.0.into_iter().map(T::from_python).collect()
    }
}

/// The text of a JSON file or of a response, which can be `str` or `bytes`.
pub enum Text {
    Bytes(PyBackedBytes),
    Text(PyBackedStr),
}

impl AsRef<[u8]> for Text {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::Text(text) => text.as_bytes(),
        }
    }
}

impl FromPyObject<'_, '_> for Text {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = {
        // The macro calls itself by this name.
        use pyo3::type_hint_union;
        type_hint_union!(
            <PyBackedStr as FromPyObject<'_, '_>>::INPUT_TYPE,
            <PyBackedBytes as FromPyObject<'_, '_>>::INPUT_TYPE
        )
    };

    fn extract(object: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
        if object.is_instance_of::<PyString>() {
            return object.extract().map(Self::Text);
        }
        match object.extract() {
            Ok(bytes) => Ok(Self::Bytes(bytes)),
            Err(_) => Err(wrong_type(&object, &["str", "bytes", "bytearray"])?),
        }
    }
}

/// A list of the model, which is a `tuple` in Python. A `list` would be a copy,
/// and changing it would have no effect on the document.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Tuple<T>(pub Vec<T>);

impl<'py, T: IntoPyObject<'py>> IntoPyObject<'py> for Tuple<T> {
    type Target = PyTuple;
    type Output = Bound<'py, PyTuple>;
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const OUTPUT_TYPE: pyo3::inspect::PyStaticExpr = pyo3::type_hint_subscript!(
        <PyTuple as pyo3::PyTypeInfo>::TYPE_HINT,
        T::OUTPUT_TYPE,
        pyo3::inspect::PyStaticExpr::Constant {
            value: pyo3::inspect::PyStaticConstant::Ellipsis,
        }
    );

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        PyTuple::new(py, self.0)
    }
}

impl<'py, T: FromPyObjectOwned<'py>> FromPyObject<'_, 'py> for Tuple<T> {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = pyo3::type_hint_subscript!(
        pyo3::type_hint_identifier!("collections.abc", "Sequence"),
        <T as FromPyObject<'_, '_>>::INPUT_TYPE
    );

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        // A `str` is a sequence too, so type checkers accept it.
        if object.is_instance_of::<PyString>() {
            let reason = "expected several values, e.g. a list, and not a `str`";
            return Err(PyTypeError::new_err(reason));
        }
        object.extract().map(Self)
    }
}

/// A parameter of `__replace__`.
pub enum Replacement<T> {
    /// It was not given.
    None,
    Value(T),
}

impl<T> Replacement<T> {
    /// The value, or else a copy of that of the field.
    pub fn or<F: Bridge<Object = T> + Clone>(self, field: &F) -> F {
        match self {
            Self::None => field.clone(),
            Self::Value(value) => F::from_python(value),
        }
    }
}

impl<'py, T: FromPyObjectOwned<'py>> FromPyObject<'_, 'py> for Replacement<T> {
    type Error = PyErr;
    #[cfg(feature = "stubs")]
    const INPUT_TYPE: pyo3::inspect::PyStaticExpr = <T as FromPyObject<'_, '_>>::INPUT_TYPE;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        object.extract().map(Self::Value).map_err(Into::into)
    }
}

pub fn fields<'py>(object: &Bound<'py, PyAny>, names: &[&str]) -> PyResult<Bound<'py, PyDict>> {
    let fields = PyDict::new(object.py());
    for name in names {
        fields.set_item(name, object.getattr(*name)?)?;
    }
    Ok(fields)
}

/// The call that creates the object, without the fields that have no value. Of a long
/// list and of the content of a file it says only the length, so that a document can be printed.
pub fn repr(object: &Bound<'_, PyAny>, names: &[&str]) -> PyResult<String> {
    let mut arguments = Vec::new();
    for (name, value) in fields(object, names)? {
        if let Ok(content) = value.cast::<PyBytes>() {
            arguments.push(format!("{name}=<{} bytes>", content.len()?));
            continue;
        }
        let value = match value.cast::<PyTuple>() {
            Ok(values) if values.is_empty() => continue,
            Ok(values) if values.len() > 6 => format!("<{} values>", values.len()),
            _ if value.is_none() => continue,
            _ => value.repr()?.to_string(),
        };
        arguments.push(format!("{name}={value}"));
    }
    let class = object.get_type().qualname()?;
    Ok(format!("{class}({})", arguments.join(", ")))
}

/// The functions of the module that work with one type of the model.
pub struct Functions<'py> {
    /// Replaces the values of this type in a part by the results of a Python function.
    pub edit: fn(&mut dyn Part, &Bound<'py, PyAny>) -> PyResult<()>,
    /// The values of this type in a part.
    pub find_all: fn(Python<'py>, &dyn Part) -> PyResult<Bound<'py, PyTuple>>,
    /// The part in an object of this type.
    pub part: fn(&Bound<'py, PyAny>) -> PyResult<Box<dyn Part>>,
    /// Changes a copy of an object of this type.
    pub changed: fn(&Bound<'py, PyAny>, &Change<'_>) -> PyResult<Py<PyAny>>,
}

type Change<'a> = dyn Fn(&mut dyn Part) -> PyResult<()> + 'a;

impl<'py> Functions<'py> {
    pub fn of<T>() -> Self
    where
        T: Part + Clone + Bridge<Object: IntoPyObject<'py> + FromPyObjectOwned<'py>>,
    {
        Self {
            edit: |within, change| {
                let mut result = Ok(());
                edit(within, |value: &mut T| {
                    // Nothing is changed after the first exception.
                    if result.is_ok() {
                        result = change
                            .call1((value.clone().to_python(),))
                            .and_then(|new| {
                                let part = part_in(&new);
                                part.inspect_err(|error| {
                                    let note = "returned by `change`";
                                    // Without the note, the error is still right.
                                    _ = error.add_note(new.py(), note);
                                })
                            })
                            .map(|new| *value = new);
                    }
                });
                result
            },
            find_all: |py, within| {
                let found = find_all::<T>(within).into_iter();
                let found: Vec<_> = found.map(|value| value.clone().to_python()).collect();
                PyTuple::new(py, found)
            },
            part: |object| Ok(Box::new(part_in::<T>(object)?)),
            changed: |object, change| {
                let mut part: T = part_in(object)?;
                change(&mut part)?;
                part.to_python().into_py_any(object.py())
            },
        }
    }
}

/// The error for an object that is not of one of these types.
pub fn wrong_type(object: &Bound<'_, PyAny>, types: &[&str]) -> PyResult<PyErr> {
    let own = object.get_type().qualname()?;
    let types = types.join("`, `");
    Ok(PyTypeError::new_err(format!(
        "`{own}` is none of `{types}`"
    )))
}

fn part_in<'py, T: Bridge<Object: FromPyObjectOwned<'py>>>(
    object: &Bound<'py, PyAny>,
) -> PyResult<T> {
    object.extract().map(T::from_python).map_err(Into::into)
}

#[expect(clippy::needless_pass_by_value, reason = "used with `map_err`")]
pub fn error(error: bimrails_bcf::Error) -> PyErr {
    Error::new_err(error.to_string())
}
