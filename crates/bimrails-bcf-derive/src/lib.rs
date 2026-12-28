//! `#[derive(Bcf)]`, which connects a type of the model with the XML of BCF and the JSON of the
//! BCF API through its `#[bcf(...)]` annotations. `docs/architecture.md` explains the tables that
//! it generates.

mod annotations;
mod condition;

use annotations::{Container, Entry, Field, Variant};
use darling::FromDeriveInput;
use darling::ast::Data;
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Ident, Result};

/// Implements reading, writing and editing based on the `#[bcf(...)]` annotations.
#[proc_macro_derive(Bcf, attributes(bcf))]
pub fn derive_bcf(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    let container = Container::from_derive_input(&input).map_err(Error::from);
    container
        .and_then(|container| expand(&container))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand(container: &Container) -> Result<TokenStream> {
    let name = &container.ident;
    let is_resource = container.resource.is_present();
    let resource = is_resource.then(|| quote!(impl crate::json::Resource for #name {}));
    let implementation = match &container.data {
        Data::Struct(fields) => structure(name, &fields.fields),
        Data::Enum(variants) if variants.iter().any(|v| v.path.is_some()) => choice(name, variants),
        Data::Enum(variants) => value_list(name, variants),
    }?;
    Ok(quote! {
        #implementation

        #resource

        impl crate::node::Part for #name {}
    })
}

fn tables(name: &Ident, entries: &[Entry]) -> TokenStream {
    let members = entries.iter().map(|entry| &entry.member);
    let bindings = entries.iter().map(|entry| &entry.binding);
    let index = 0..entries.len();
    quote! {
        impl #name {
            const MEMBERS: &'static [crate::rules::Member] = &[#(#members),*];
        }

        impl crate::xml::binding::Bindings for #name {
            const BINDINGS: &'static [crate::xml::binding::Binding] = &[
                #(crate::xml::binding::Binding {
                    member: &Self::MEMBERS[#index],
                    #bindings
                }),*
            ];
        }
    }
}

/// Implements reading from `element` in `form` with this body.
fn read(name: &Ident, body: &TokenStream) -> TokenStream {
    quote! {
        impl crate::xml::read::Read for #name {
            fn read(
                element: &crate::xml::tree::Element,
                form: crate::xml::binding::Form,
            ) -> Option<Self> {
                #body
            }
        }
    }
}

fn structure(name: &Ident, fields: &[Field]) -> Result<TokenStream> {
    let idents: Vec<_> = fields.iter().filter_map(|f| f.ident.as_ref()).collect();
    let names: Vec<String> = idents.iter().map(ToString::to_string).collect();
    let entries = fields.iter().map(|f| f.entry(&names));
    let tables = tables(name, &entries.collect::<Result<Vec<_>>>()?);
    let index: Vec<_> = (0..fields.len()).collect();
    let bindings = quote!(<Self as crate::xml::binding::Bindings>::BINDINGS);
    let xml = read(
        name,
        &quote! {
            let value = Self {
                #(#idents: crate::xml::read::ReadField::read_field(
                    &#bindings[#index], element, form,
                ),)*
            };
            (!crate::node::Node::is_blank(&value)).then_some(value)
        },
    );
    Ok(quote! {
        #tables

        #xml

        impl crate::node::Node for #name {
            fn parts(&self) -> Vec<(&'static crate::rules::Member, &dyn crate::node::Slot)> {
                vec![#((&Self::MEMBERS[#index], &self.#idents)),*]
            }

            fn parts_mut(&mut self) -> Vec<(&'static crate::rules::Member, &mut dyn crate::node::Slot)> {
                vec![#((&Self::MEMBERS[#index], &mut self.#idents)),*]
            }
        }
    })
}

fn choice(name: &Ident, variants: &[Variant]) -> Result<TokenStream> {
    let entries = variants.iter().map(Variant::entry);
    let tables = tables(name, &entries.collect::<Result<Vec<_>>>()?);
    let mut reads = Vec::new();
    let (mut parts, mut parts_mut) = (Vec::new(), Vec::new());
    let bindings = quote!(<Self as crate::xml::binding::Bindings>::BINDINGS);
    for (i, variant) in variants.iter().enumerate() {
        let ident = &variant.ident;
        let Some(ty) = variant.ty() else {
            return Err(Error::new(ident.span(), "expected a value"));
        };
        let member = quote!(&Self::MEMBERS[#i]);
        parts.push(quote!(Self::#ident(value) => vec![(#member, value)]));
        parts_mut.push(quote!(Self::#ident(value) => vec![(#member, value)]));
        reads.push(quote!(Some(#i) => {
            <#ty as crate::xml::read::Read>::read(element, form).map(Self::#ident)
        }));
    }
    let xml = read(
        name,
        &quote! {
            match crate::xml::binding::variant(#bindings, element, form) {
                #(#reads)*
                _ => None,
            }
        },
    );
    Ok(quote! {
        #tables

        #xml

        impl crate::node::Node for #name {
            fn parts(&self) -> Vec<(&'static crate::rules::Member, &dyn crate::node::Slot)> {
                match self {
                    #(#parts,)*
                }
            }

            fn parts_mut(&mut self) -> Vec<(&'static crate::rules::Member, &mut dyn crate::node::Slot)> {
                match self {
                    #(#parts_mut,)*
                }
            }
        }
    })
}

fn value_list(name: &Ident, variants: &[Variant]) -> Result<TokenStream> {
    let (mut idents, mut values) = (Vec::new(), Vec::new());
    for variant in variants {
        let ident = &variant.ident;
        let Some(value) = &variant.value else {
            return Err(Error::new(ident.span(), "expected `path` or `value`"));
        };
        idents.push(ident);
        values.push(value);
    }
    let xml = read(
        name,
        &quote! {
            _ = form;
            element.text.parse().ok()
        },
    );
    let list = idents.iter().zip(&values);
    let list = list.map(|(ident, value)| format!(" - `{ident}`: `{value}`"));
    let expected = format!("must be one of `{}`", join(&values));
    Ok(quote! {
        impl #name {
            /// Returns the text of the value, as in Python:
            ///
            #(#[doc = #list])*
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    #(Self::#idents => #values,)*
                }
            }
        }

        impl std::fmt::Display for #name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.as_str())
            }
        }

        impl std::str::FromStr for #name {
            type Err = crate::Error;

            fn from_str(text: &str) -> Result<Self, crate::Error> {
                match text {
                    #(#values => Ok(Self::#idents),)*
                    _ => Err(crate::Error::new(format!("`{text}`"), #expected)),
                }
            }
        }

        #xml

        impl crate::xml::binding::Bindings for #name {}

        impl crate::node::Node for #name {
            fn leaf(&self) -> Option<crate::node::Leaf<'_>> {
                Some(crate::node::Leaf::Text(self.as_str()))
            }
        }
    })
}

fn join(values: &[&String]) -> String {
    let values: Vec<_> = values.iter().map(|value| value.as_str()).collect();
    values.join("`, `")
}
