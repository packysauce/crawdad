//! `#[purpose]`: one line declares a device kind, its durable key, and optionally its place in
//! the host-side catalogue.
//!
//! The shape is pharse's `#[capability]`, lifted rather than reinvented: the attribute is the
//! declaration, `darling` parses it, and the *facts* live in the `Purpose` impl this emits, so
//! there are never two spellings of a key to drift apart.

use darling::ast::NestedMeta;
use darling::FromMeta;
use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Fields, ItemStruct};

#[derive(Debug, FromMeta)]
struct PurposeAttrs {
    /// The durable name the table stores, e.g. `"rtc"`.
    key: String,
    /// What a diagnostic prints, e.g. `"Real-time clock"`.
    name: String,
    /// Also add the purpose to `soc::cap::all_purposes` through `inventory`.
    ///
    /// Host builds only: the kernel is `no_std` and has no `.init_array` runner, so a driver
    /// linked into the kernel must leave this off. Opt-in rather than automatic is what keeps
    /// that choice visible at the declaration.
    #[darling(default)]
    catalogue: bool,
}

/// Declare a purpose: `#[purpose(key = "rtc", name = "Real-time clock")] pub struct Rtc;`.
///
/// Emits the `Purpose` impl, and — when `catalogue` is set — the `inventory` registration
/// `all_purposes` reads.
#[proc_macro_attribute]
pub fn purpose(attr: TokenStream, item: TokenStream) -> TokenStream {
    let parsed = parse_macro_input!(item as ItemStruct);
    match expand(&parsed, attr.into()) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.write_errors().into(),
    }
}

fn expand(
    item: &ItemStruct,
    attr: proc_macro2::TokenStream,
) -> darling::Result<proc_macro2::TokenStream> {
    let meta = NestedMeta::parse_meta_list(attr)?;
    let attrs = PurposeAttrs::from_list(&meta)?;

    if !matches!(item.fields, Fields::Unit) {
        return Err(darling::Error::custom(format!(
            "`{}` is a purpose marker and must be a unit struct",
            item.ident
        )));
    }
    if attrs.key.trim().is_empty() {
        return Err(darling::Error::custom("purpose key cannot be empty"));
    }
    if attrs.name.trim().is_empty() {
        return Err(darling::Error::custom("purpose name cannot be empty"));
    }

    let ident = &item.ident;
    let key = attrs.key;
    let name = attrs.name;
    let noun = ident.to_string();

    let catalogue = if attrs.catalogue {
        quote! {
            ::soc::__private::inventory::submit! {
                ::soc::cap::PurposeRegistration {
                    key: <#ident as ::soc::cap::Purpose>::KEY,
                    name: <#ident as ::soc::cap::Purpose>::NAME,
                    type_name: #noun,
                }
            }
        }
    } else {
        quote! {}
    };

    // The item is re-emitted unchanged, so its docs and derives survive; only the impl and the
    // registration are added.
    Ok(quote! {
        #item

        impl ::soc::cap::Purpose for #ident {
            const KEY: &'static str = #key;
            const NAME: &'static str = #name;
        }

        #catalogue
    })
}
