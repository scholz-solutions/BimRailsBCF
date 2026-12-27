//! The syntax of the conditions in `#[bcf(...)]` annotations.
//!
//! A condition is a list of clauses separated by `|` and holds if one of them does. A
//! clause is a list of tokens separated by spaces, which must all hold:
//!
//! | Token | holds |
//! |---|---|
//! | `2.1`, `3.0` | in documents of this version |
//! | `+url`, `!+url` | if this field of the same struct has a value, or has none |
//!
//! Names in conditions are those of the model, not of the XML. An unknown field is a compile
//! error.
//!
//! Annotations with a value can depend on conditions. They are a list of parts
//! `condition: value` separated by `|`, and the first part whose condition holds applies.
//! A part without a condition always holds.

use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote};

/// The versions; each is a variant of `crate::Version`.
pub(crate) const VERSIONS: [&str; 2] = ["2.1", "3.0"];

#[derive(Clone, Default)]
pub(crate) struct Clause {
    version: Option<String>,
    present: Vec<String>,
    absent: Vec<String>,
}

/// The clauses of a condition. Without any, the condition never holds.
#[derive(Clone, Default)]
pub(crate) struct Cond(Vec<Clause>);

impl Clause {
    /// `fields` are the names of the fields that the clause can test.
    fn parse(text: &str, fields: &[String]) -> Result<Self, String> {
        let known = |name: &str| match fields.iter().find(|own| *own == name) {
            Some(name) => Ok(name.clone()),
            None => Err(format!("unknown field `{name}`")),
        };
        let mut clause = Self::default();
        for token in text.split_whitespace() {
            if VERSIONS.contains(&token) {
                if let Some(first) = clause.version.replace(token.to_owned()) {
                    return Err(format!("both `{first}` and `{token}` in one clause"));
                }
            } else if let Some(field) = token.strip_prefix("!+") {
                clause.absent.push(known(field)?);
            } else if let Some(field) = token.strip_prefix('+') {
                clause.present.push(known(field)?);
            } else {
                return Err(format!("unknown token `{token}`"));
            }
        }
        if text.trim().is_empty() {
            return Err("empty condition".to_owned());
        }
        Ok(clause)
    }
}

impl Cond {
    pub(crate) fn always() -> Self {
        Self(vec![Clause::default()])
    }

    pub(crate) fn parse(text: &str, fields: &[String]) -> Result<Self, String> {
        let clauses = text.split('|').map(|clause| Clause::parse(clause, fields));
        Ok(Self(clauses.collect::<Result<_, _>>()?))
    }
}

/// The parts of an annotation with conditions, which can test `fields`.
fn parts<'a>(text: &'a str, fields: &[String]) -> Result<Vec<(Clause, &'a str)>, String> {
    let parts = text.split('|').map(|part| {
        let (clause, value) = match part.split_once(": ") {
            Some((cond, value)) => (Clause::parse(cond, fields)?, value),
            None => (Clause::default(), part),
        };
        Ok((clause, value.trim()))
    });
    parts.collect()
}

/// Generates `&[(clause, value), …]` for an annotation with conditions, which can test
/// `fields`. `value` parses a single value.
pub(crate) fn valued(
    text: Option<&str>,
    fields: &[String],
    value: impl Fn(&str) -> Result<TokenStream, String>,
) -> Result<TokenStream, String> {
    let parts = text.map_or(Ok(Vec::new()), |text| parts(text, fields))?;
    let parts = parts.into_iter().map(|(clause, text)| {
        let value = value(text)?;
        Ok(quote!((#clause, #value)))
    });
    let parts = parts.collect::<Result<Vec<_>, String>>()?;
    Ok(quote!(&[#(#parts),*]))
}

/// The value of an annotation in each of the [`VERSIONS`], if it only depends on them.
pub(crate) fn by_version(text: &str) -> Result<Vec<String>, String> {
    let parts = parts(text, &[])?;
    let values = VERSIONS.iter().map(|version| {
        let mut parts = parts.iter();
        let own = parts.find(|(it, _)| it.version.as_deref().is_none_or(|own| own == *version));
        let own = own.ok_or_else(|| format!("no value for version {version}"))?;
        Ok(own.1.to_owned())
    });
    values.collect()
}

impl ToTokens for Clause {
    fn to_tokens(&self, out: &mut TokenStream) {
        let version = self.version.as_ref().map_or_else(
            || quote!(None),
            |version| {
                let name = format_ident!("V{}", version.replace('.', "_"));
                quote!(Some(crate::Version::#name))
            },
        );
        let (present, absent) = (&self.present, &self.absent);
        out.extend(quote!(crate::rules::Clause {
            version: #version,
            present: &[#(#present),*],
            absent: &[#(#absent),*],
        }));
    }
}

impl ToTokens for Cond {
    fn to_tokens(&self, out: &mut TokenStream) {
        let clauses = &self.0;
        out.extend(quote!(&[#(#clauses),*]));
    }
}
