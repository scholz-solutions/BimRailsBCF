//! The `#[bcf(...)]` annotations of types, fields and variants, and the table entries made from
//! them.

use darling::util::{Flag, Override};
use darling::{FromDeriveInput, FromField, FromVariant, ast};
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::Error;
use syn::spanned::Spanned;

use crate::condition::{Cond, valued};

/// The annotations of a type.
#[derive(FromDeriveInput)]
#[darling(attributes(bcf), supports(struct_named, enum_unit, enum_newtype))]
pub(crate) struct Container {
    pub(crate) ident: syn::Ident,
    pub(crate) data: ast::Data<Variant, Field>,
    /// The BCF API exchanges values of this type as JSON.
    pub(crate) resource: Flag,
}

/// The annotations of a field.
#[derive(FromField)]
#[darling(attributes(bcf))]
pub(crate) struct Field {
    pub(crate) ident: Option<syn::Ident>,
    pub(crate) ty: syn::Type,
    /// Elements that lead to the value, e.g. `Topic/Title` or `@Guid`; can have conditions. The
    /// last one can also be `.` for the element itself, or `*` for its children, named by the
    /// variants.
    path: Option<String>,
    /// Keys that lead to the value in the JSON of the BCF API; the name of the field if
    /// missing. An empty text says that the API does not have it. An empty list is written if
    /// the keys end with `[]`.
    json: Option<String>,
    /// Condition under which the field is not allowed.
    forbidden: Option<String>,
    /// Without this field, the file is wrong; optionally only under a condition.
    required: Option<Override<String>>,
    /// Condition under which an empty element is written if there is no value.
    blank: Option<String>,
    /// How the text has to look, e.g. `guid`: a variant of `crate::format::Format`.
    format: Option<String>,
    /// Which numbers are allowed, e.g. `positive`: a variant of `crate::format::Range`.
    range: Option<String>,
}

/// The annotations of a variant.
#[derive(FromVariant)]
#[darling(attributes(bcf))]
pub(crate) struct Variant {
    pub(crate) ident: syn::Ident,
    pub(crate) fields: ast::Fields<syn::Type>,
    /// Element of a variant of a choice.
    pub(crate) path: Option<String>,
    /// Its key in the JSON of the BCF API.
    json: Option<String>,
    /// Text of a variant of a value list.
    pub(crate) value: Option<String>,
}

type Tokens = Result<TokenStream, String>;

/// The parts of a path separated by `/`.
fn names(path: &str) -> TokenStream {
    let names = path.split('/').filter(|name| !name.is_empty());
    quote!(&[#(#names),*])
}

/// The table entries of a field or variant.
pub(crate) struct Entry {
    pub(crate) member: TokenStream,
    pub(crate) binding: TokenStream,
}

/// The location of the values of type `ty`.
fn binding(path: &str, json: &str, ty: &TokenStream) -> Tokens {
    if path.split('|').all(|part| part.contains(": ")) {
        return Err("expected a path without a version at the end".to_owned());
    }
    let path = valued(Some(path), &[], |path| Ok(names(path)))?;
    let keys = json.strip_suffix("[]");
    let is_kept = keys.is_some();
    let json = names(keys.unwrap_or(json));
    Ok(quote! {
        path: #path,
        json: #json,
        is_kept: #is_kept,
        inner: <#ty as crate::xml::binding::Bindings>::BINDINGS,
    })
}

impl Field {
    /// `names` are the names of all fields.
    pub(crate) fn entry(&self, names: &[String]) -> syn::Result<Entry> {
        let span = self.ident.as_ref().map_or(self.ty.span(), Spanned::span);
        let error = |e: String| Error::new(span, e);
        let Some(path) = &self.path else {
            return Err(Error::new(span, "expected `path`"));
        };
        let name = self.ident.as_ref().map(ToString::to_string);
        let name = name.unwrap_or_default();
        let member = self.member(&name, names, span).map_err(error)?;
        let ty = &self.ty;
        let ty = quote!(<#ty as crate::xml::read::ReadField>::Value);
        let json = self.json.as_deref().unwrap_or(&name);
        let binding = binding(path, json, &ty).map_err(error)?;
        Ok(Entry { member, binding })
    }

    fn member(&self, name: &str, names: &[String], span: Span) -> Tokens {
        let ty = &self.ty;
        let cond =
            |text: Option<&str>| text.map_or(Ok(Cond::default()), |text| Cond::parse(text, names));
        let forbidden = cond(self.forbidden.as_deref())?;
        let blank = cond(self.blank.as_deref())?;
        let required = match &self.required {
            Some(Override::Inherit) => Cond::always(),
            Some(Override::Explicit(text)) => Cond::parse(text, names)?,
            None => Cond::default(),
        };
        let variant = |text: &str| {
            let words = text.split('_').map(|word| {
                let (first, rest) = word.split_at_checked(1).unwrap_or_default();
                first.to_uppercase() + rest
            });
            format_ident!("{}", words.collect::<String>(), span = span)
        };
        let format = valued(self.format.as_deref(), names, |text| {
            let name = variant(text);
            Ok(quote!(crate::format::Format::#name))
        })?;
        let range = valued(self.range.as_deref(), names, |text| {
            let name = variant(text);
            Ok(quote!(crate::format::Range::#name))
        })?;
        Ok(quote!(crate::rules::Member {
            name: #name,
            holds: <#ty as crate::node::Field>::HOLDS,
            forbidden: #forbidden,
            required: #required,
            blank: #blank,
            format: #format,
            range: #range,
        }))
    }
}

impl Variant {
    /// The type of the variant's value; none for a unit variant.
    pub(crate) fn ty(&self) -> Option<&syn::Type> {
        self.fields.fields.first()
    }

    pub(crate) fn entry(&self) -> syn::Result<Entry> {
        let error = |e: &str| Error::new(self.ident.span(), e);
        let path = self.path.as_deref();
        let path = path.ok_or_else(|| error("expected `path`"))?;
        let json = self.json.as_deref();
        let json = json.ok_or_else(|| error("expected `json`"))?;
        let ty = self.ty().ok_or_else(|| error("expected a value"))?;
        let name = self.ident.to_string();
        let member = quote!(crate::rules::Member {
            name: #name,
            holds: crate::rules::Holds::Variant,
            forbidden: &[],
            required: &[],
            blank: &[],
            format: &[],
            range: &[],
        });
        let binding = binding(path, json, &quote!(#ty)).map_err(|it| error(&it))?;
        Ok(Entry { member, binding })
    }
}
