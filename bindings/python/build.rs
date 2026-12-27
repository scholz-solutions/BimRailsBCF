//! Generates the Python classes from the source of the Rust model, so that no
//! wrappers have to be written by hand.
//!
//! | Rust | Python |
//! |---|---|
//! | struct | immutable class with keyword arguments and `__replace__` |
//! | enum with content | class with a subclass for each variant |
//! | value list | `str`; the documentation of a field names the texts of its list |
//! | `Number` | `float` |
//! | `DateTime` | `datetime.datetime` |
//!
//! The types that the BCF API exchanges also get `to_json` and `from_json`. The notice and
//! the difference get classes in the same way, but are no parts of the model.
//!
//! The wrapper of `Topic` is called `PyTopic` in Rust and `Topic` in Python. The
//! trait `Bridge` in `src/bridge.rs` defines the Python type of each field and
//! converts the values.

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Expr, Field, Ident, Item, ItemEnum, ItemStruct, Lit, LitStr, Meta, Token, Type,
    Visibility,
};

const LIBRARY: &str = "../../crates/bimrails-bcf/src";

/// All enums by name. Those that are value lists have texts, each with its documentation.
type Enums = HashMap<String, Vec<(String, String)>>;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={LIBRARY}");
    let library = Path::new(LIBRARY);
    let mut paths = Vec::new();
    for entry in fs::read_dir(library.join("model"))? {
        paths.push(entry?.path());
    }
    paths.sort();
    let model = items_of(&paths)?;
    let others = items_of(&["notices.rs", "compare.rs"].map(|name| library.join(name)))?;
    let enums = model.iter().chain(&others).filter_map(|item| match item {
        Item::Enum(item) => Some((item.ident.to_string(), texts(item))),
        _ => None,
    });
    let enums: Enums = enums.collect();
    let (mut code, parts) = classes(&model, &enums);
    let (other_code, others) = classes(&others, &enums);
    code.extend(other_code);
    code.extend(module(parts.iter().chain(&others)));
    code.extend(functions(&parts));
    let path = Path::new(&env::var("OUT_DIR")?).join("model.rs");
    fs::write(path, code.to_string())?;
    Ok(())
}

/// The public types in the files.
fn items_of(paths: &[PathBuf]) -> Result<Vec<Item>, Box<dyn Error>> {
    let mut items = Vec::new();
    for path in paths {
        items.extend(syn::parse_file(&fs::read_to_string(path)?)?.items);
    }
    items.retain(|item| match item {
        Item::Struct(ItemStruct { vis, .. }) | Item::Enum(ItemEnum { vis, .. }) => {
            matches!(vis, Visibility::Public(_))
        }
        _ => false,
    });
    Ok(items)
}

/// Generates the classes, and returns the names of their types.
fn classes<'a>(items: &'a [Item], enums: &Enums) -> (TokenStream, Vec<&'a Ident>) {
    let (mut code, mut names) = (TokenStream::new(), Vec::new());
    for item in items {
        let (name, class) = match item {
            Item::Struct(item) => (&item.ident, structure(item, enums)),
            Item::Enum(item) if is_choice(item) => (&item.ident, choice(item)),
            Item::Enum(item) => {
                code.extend(value_list(item));
                continue;
            }
            _ => continue,
        };
        code.extend(class);
        names.push(name);
    }
    (code, names)
}

/// Generates a class that wraps a struct.
fn structure(item: &ItemStruct, enums: &Enums) -> TokenStream {
    let (name, docs) = (&item.ident, docs(&item.attrs));
    let (class, python) = (format_ident!("Py{name}"), name.to_string());
    let getters = item.fields.iter().map(|f| getter(f, enums));
    let names: Vec<_> = item.fields.iter().filter_map(|f| f.ident.clone()).collect();
    let types: Vec<_> = item.fields.iter().map(|f| &f.ty).collect();
    let defaults = types.iter().map(|ty| default(ty, enums));
    let methods = methods(&names);
    let is_resource = options(&item.attrs).any(|option| option.path().is_ident("resource"));
    let json = is_resource.then(|| json(&class));
    quote! {
        #docs
        #[pyclass(frozen, eq, hash, from_py_object, name = #python, module = "bimrails_bcf")]
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub struct #class(pub #name);

        #[pymethods]
        impl #class {
            #(#getters)*

            #[new]
            #[pyo3(signature = (*, #(#names #defaults),*))]
            #[allow(clippy::too_many_arguments, reason = "keywords in Python")]
            fn __new__(#(#names: <#types as Bridge>::Object),*) -> Self {
                Self(#name { #(#names: Bridge::from_python(#names)),* })
            }

            /// Returns a copy with changed fields, as `copy.replace` does.
            #[pyo3(signature = (*, #(#names = Replacement::None),*))]
            #[allow(clippy::too_many_arguments, reason = "keywords in Python")]
            fn __replace__(
                &self,
                #(#names: Replacement<<#types as Bridge>::Object>),*
            ) -> Self {
                Self(#name { #(#names: #names.or(&self.0.#names)),* })
            }

            #methods
        }

        #json

        impl Bridge for #name {
            type Object = #class;

            fn to_python(self) -> #class {
                #class(self)
            }

            fn from_python(value: #class) -> Self {
                value.0
            }
        }
    }
}

/// The methods for the JSON of the BCF API.
fn json(class: &Ident) -> TokenStream {
    quote! {
        #[pymethods]
        impl #class {
            /// Writes the part as a JSON object of the BCF API 3.0.
            ///
            /// Fields without a value are left out, except for the lists of `Extensions`. So are
            /// those that the API does not have in this object, e.g. the comments of a topic,
            /// which have an address of their own.
            ///
            /// Numbers that are infinite or `NaN` become `null`, because JSON does not have them.
            ///
            /// The JSON can have fields that a certain request does not know, e.g. the `guid` of
            /// a new topic, and lacks those that only a server knows, e.g. the `topic_guid` of a
            /// comment.
            fn to_json(&self, py: Python<'_>) -> String {
                py.detach(|| self.0.to_json())
            }

            /// Reads the part from a JSON object of the BCF API 3.0.
            ///
            /// Every field can be missing or `null`. Unknown fields are ignored.
            ///
            /// Args:
            ///     data: The JSON, e.g. the body of a response.
            ///
            /// Raises:
            ///     Error: The data is not JSON or no object, or an image is not Base64.
            #[staticmethod]
            fn from_json(py: Python<'_>, data: Text) -> PyResult<Self> {
                let part = py.detach(|| Resource::from_json(data));
                part.map(Self).map_err(error)
            }
        }
    }
}

/// The methods that every class with these fields has.
fn methods(fields: &[Ident]) -> TokenStream {
    quote! {
        fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
            repr(slf.as_any(), &[#(stringify!(#fields)),*])
        }

        // Nobody can change the object, so it is its own copy.
        fn __copy__(slf: Py<Self>) -> Py<Self> {
            slf
        }

        fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
            slf
        }

        fn __getnewargs_ex__<'py>(slf: &Bound<'py, Self>) -> PyResult<((), Bound<'py, PyDict>)> {
            Ok(((), fields(slf.as_any(), &[#(stringify!(#fields)),*])?))
        }
    }
}

fn getter(field: &Field, enums: &Enums) -> TokenStream {
    let (name, ty, docs) = (&field.ident, &field.ty, docs(&field.attrs));
    let texts = allowed_texts(field, enums);
    let title = texts
        .first()
        .map(|_| quote!(#[doc = ""] #[doc = " Allowed texts:"] #[doc = ""]));
    let texts = texts
        .iter()
        .map(|(text, docs)| format!(" - `{text}`: {docs}"));
    quote! {
        #docs
        #title
        #(#[doc = #texts])*
        #[getter]
        fn #name(&self) -> <#ty as Bridge>::Object {
            self.0.#name.clone().to_python()
        }
    }
}

/// The texts of the value list of a field.
fn allowed_texts(field: &Field, enums: &Enums) -> Vec<(String, String)> {
    let names = names(&field.ty);
    let texts = names.last().and_then(|name| enums.get(name)).cloned();
    texts.unwrap_or_default()
}

/// The names in a type, e.g. `Option` and `Camera`.
fn names(ty: &Type) -> Vec<String> {
    let text = ty.to_token_stream().to_string();
    let names = text.split(|c: char| !c.is_alphanumeric());
    names
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The default value of a constructor parameter, if it has one. A value of a list has to be
/// given.
fn default(ty: &Type, enums: &Enums) -> Option<TokenStream> {
    match names(ty).first().map(String::as_str) {
        Some("Option") => Some(quote!(= None)),
        Some(name) if enums.contains_key(name) => None,
        Some("bool" | "String") => None,
        _ => Some(quote!(= <#ty as Default>::default().to_python())),
    }
}

/// Lists the texts of a value list, which are a `Literal` in Python.
fn value_list(item: &ItemEnum) -> TokenStream {
    let name = &item.ident;
    let variants: Vec<_> = item.variants.iter().map(|variant| &variant.ident).collect();
    quote! {
        impl Named for #name {
            const ALL: &[Self] = &[#(Self::#variants),*];
            #[cfg(feature = "stubs")]
            const HINT: pyo3::inspect::PyStaticExpr = pyo3::type_hint_subscript!(
                pyo3::type_hint_identifier!("typing", "Literal"),
                #(pyo3::inspect::PyStaticExpr::Constant {
                    value: pyo3::inspect::PyStaticConstant::Str(Self::#variants.as_str()),
                }),*
            );

            fn name(self) -> &'static str {
                self.as_str()
            }
        }

        impl Bridge for #name {
            type Object = Name<Self>;

            fn to_python(self) -> Name<Self> {
                Name(self)
            }

            fn from_python(value: Name<Self>) -> Self {
                value.0
            }
        }
    }
}

/// Generates a class for a choice, with a subclass for each variant. The content of a
/// variant is the field `value`.
///
/// Where a choice is expected, the content alone is enough, because its type tells the
/// variant: a `PerspectiveCamera` stands for `Camera.Perspective(…)`.
fn choice(item: &ItemEnum) -> TokenStream {
    let (name, docs) = (&item.ident, docs(&item.attrs));
    let (class, python) = (format_ident!("Py{name}"), name.to_string());
    let methods = methods(&[format_ident!("value")]);
    let variants = item.variants.iter();
    let variants = variants.filter_map(|it| Some((&it.ident, &it.fields.iter().next()?.ty)));
    let (idents, types): (Vec<_>, Vec<_>) = variants.unzip();
    let contents = types.iter().filter_map(|ty| names(ty).pop());
    let contents = contents.map(|name| {
        if name == "String" {
            "str".to_owned()
        } else {
            name
        }
    });
    let variant_docs = item.variants.iter().map(|it| self::docs(&it.attrs));
    quote! {
        #docs
        #[pyclass(
            frozen, eq, hash, name = #python, module = "bimrails_bcf"
        )]
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub enum #class {
            #(#variant_docs #idents { value: <#types as Bridge>::Object }),*
        }

        #[pymethods]
        impl #class {
            /// What the variant contains.
            // Each variant has a getter of its own. This one tells type checkers that every
            // value has it.
            #[getter]
            fn value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
                match self {
                    #(Self::#idents { value } => value.clone().into_py_any(py)),*
                }
            }

            #methods
        }

        impl FromPyObject<'_, '_> for #class {
            type Error = PyErr;
            #[cfg(feature = "stubs")]
            const INPUT_TYPE: pyo3::inspect::PyStaticExpr = {
                // The macro calls itself by this name.
                use pyo3::type_hint_union;
                type_hint_union!(
                    <Self as pyo3::PyTypeInfo>::TYPE_HINT,
                    #(<<#types as Bridge>::Object as FromPyObject<'_, '_>>::INPUT_TYPE),*
                )
            };

            fn extract(object: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
                if let Ok(choice) = object.cast::<Self>() {
                    Ok(choice.get().clone())
                } #(else if let Ok(value) = object.extract() {
                    Ok(Self::#idents { value })
                })* else {
                    Err(wrong_type(&object, &[#python, #(#contents),*])?)
                }
            }
        }

        impl Bridge for #name {
            type Object = #class;

            fn to_python(self) -> #class {
                match self {
                    #(Self::#idents(value) => #class::#idents { value: value.to_python() }),*
                }
            }

            fn from_python(value: #class) -> Self {
                match value {
                    #(#class::#idents { value } => Self::#idents(Bridge::from_python(value))),*
                }
            }
        }
    }
}

fn module<'a>(types: impl Iterator<Item = &'a &'a Ident>) -> TokenStream {
    let classes = types.map(|name| format_ident!("Py{name}"));
    quote! {
        #[pymodule]
        mod _core {
            #[pymodule_export]
            use super::{#(#classes),*};
            #[pymodule_export]
            use crate::functions::{edit, find_all};
        }
    }
}

/// Generates `functions`, which returns those for the class of the model that `is` accepts.
/// `kind` is for the error if there is none.
fn functions(parts: &[&Ident]) -> TokenStream {
    let classes = parts.iter().map(|name| format_ident!("Py{name}"));
    quote! {
        pub fn functions<'py>(
            kind: &Bound<'py, PyType>,
            is: impl Fn(&Bound<'py, PyType>) -> bool,
        ) -> PyResult<Functions<'py>> {
            let py = kind.py();
            let all = [#((py.get_type::<#classes>(), Functions::of::<#parts>())),*];
            let found = all.into_iter().find(|(class, _)| is(class));
            found.map(|(_, functions)| functions).ok_or_else(|| {
                PyTypeError::new_err(format!("{kind} is no class of the model, or only a variant of one"))
            })
        }
    }
}

/// Whether the variants are elements and not texts.
fn is_choice(item: &ItemEnum) -> bool {
    let mut variants = item.variants.iter();
    variants.any(|variant| option(&variant.attrs, "path").is_some())
}

/// Whether the variants name their texts.
fn has_texts(item: &ItemEnum) -> bool {
    let mut variants = item.variants.iter();
    variants.any(|variant| option(&variant.attrs, "value").is_some())
}

/// The texts of a list with their documentation. A choice has none.
fn texts(item: &ItemEnum) -> Vec<(String, String)> {
    let is_kind = !has_texts(item) && !is_choice(item);
    let variants = item.variants.iter();
    let texts = variants.filter_map(|variant| {
        // The name of a kind has the words of its variant, e.g. `not allowed`.
        let kind = || is_kind.then(|| words(&variant.ident));
        let text = option(&variant.attrs, "value").or_else(kind)?;
        Some((text, doc_text(&variant.attrs)?.trim().replace('\n', "")))
    });
    texts.collect()
}

fn words(name: &Ident) -> String {
    let mut words = String::new();
    for c in name.to_string().chars() {
        if c.is_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.extend(c.to_lowercase());
    }
    words
}

/// The text of an option in `#[bcf(name = "…")]`.
fn option(attributes: &[Attribute], name: &str) -> Option<String> {
    let option = options(attributes).find(|option| option.path().is_ident(name))?;
    let value = &option.require_name_value().ok()?.value;
    Some(syn::parse2::<LitStr>(value.to_token_stream()).ok()?.value())
}

/// The options in `#[bcf(…)]`.
fn options(attributes: &[Attribute]) -> impl Iterator<Item = Meta> {
    let own = attributes.iter().filter(|a| a.path().is_ident("bcf"));
    let options = own.filter_map(|attribute| {
        let options = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated);
        options.ok()
    });
    options.flatten()
}

/// The documentation as Python has it, without links.
fn docs(attributes: &[Attribute]) -> Option<TokenStream> {
    let text = doc_text(attributes)?;
    let lines = text.split('\n');
    Some(quote!(#(#[doc = #lines])*))
}

fn doc_text(attributes: &[Attribute]) -> Option<String> {
    let docs = attributes.iter().filter(|a| a.path().is_ident("doc"));
    let lines = docs.filter_map(|a| match &a.meta.require_name_value().ok()?.value {
        Expr::Lit(text) => match &text.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    });
    let lines: Vec<_> = lines.collect();
    (!lines.is_empty()).then(|| without_links(&lines.join("\n")))
}

/// Replaces links by their texts, e.g. `[Document::notices]` by `Document.notices`.
fn without_links(text: &str) -> String {
    let mut parts = text.split('[');
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part.split_once(']') {
            Some((label, rest)) if label.starts_with('`') || rest.starts_with('(') => {
                result += &label.replace("::", ".");
                let target = rest.strip_prefix('(').and_then(|rest| rest.split_once(')'));
                result += target.map_or(rest, |(_, rest)| rest);
            }
            _ => {
                result.push('[');
                result += part;
            }
        }
    }
    result
}
