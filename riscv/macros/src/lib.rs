//! `#[device]`: a register struct that emits its own capability and `const fn init`.
//!
//! A proc macro emits raw tokens, and the paths in them resolve at the *use* site — so this crate
//! needs to know nothing about its caller. The emitted code names `::soc::…`, which resolves inside
//! `soc` because its `lib.rs` has `extern crate self as soc` (the proc-macro substitute for
//! `$crate`). A register file that is *addressed* rather than laid out in a window does not need a
//! macro at all: `strum`'s `VariantArray` and a cast do it, and `isa`'s CSR enum is written that way.
//!
//! The fields are the register map. Packed by width in declaration order; `#[at(0x5)]` places a
//! sparse register; `#[ro]`/`#[wo]` set access; the struct's doc line is the capability's name
//! and each field's doc is its register's. The attribute emits `Capability`, the register consts,
//! `REGISTERS`, and the inherent `init` that threads the machine's table.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{parse_macro_input, Field, Fields, ItemStruct, Lit, Meta, Token, Type};

#[proc_macro_attribute]
pub fn device(attr: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as ItemStruct);
    match expand(attr.into(), &item) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn expand(attr: TokenStream2, item: &ItemStruct) -> syn::Result<TokenStream2> {
    let (kind, spade) = args(attr)?;
    let ident = &item.ident;
    let key = snake(&ident.to_string());
    let name = doc_line(&item.attrs).unwrap_or_else(|| ident.to_string());
    let doc = doc_text(&item.attrs);
    let kind = syn::Ident::new(&kind, ident.span());
    let device = match spade {
        Some(path) => quote!(Some(#path)),
        None => quote!(None),
    };

    // Re-emit the struct with the field attributes stripped, so rustc never sees `#[at]`/`#[ro]`.
    let mut cleaned = item.clone();
    let mut decls = Vec::new();
    let mut rows = Vec::new();
    let mut offset = 0u32;

    if let Fields::Named(named) = &item.fields {
        for field in &named.named {
            let name = field.ident.as_ref().expect("named field");
            let bits = width(&field.ty)?;
            let align = (bits / 8).max(1);
            offset = offset.div_ceil(align) * align;
            if let Some(at) = at(field)? {
                offset = at;
            }
            let string = name.to_string();
            let upper = syn::Ident::new(&string.to_uppercase(), name.span());
            let access = access(field);
            let doc = doc_line(&field.attrs).unwrap_or_default();
            decls.push(quote! {
                pub const #upper: ::soc::cap::RegisterName =
                    ::soc::cap::RegisterName::new(#string);
            });
            rows.push(quote! {
                ::soc::machine::register(#string)
                    .at(#offset)
                    .width(#bits as u16)
                    .access(::soc::machine::Access::#access)
                    .doc(#doc)
            });
            offset += bits / 8;
        }
    }
    strip(&mut cleaned.fields);

    Ok(quote! {
        #[allow(dead_code)]
        #cleaned

        impl ::soc::cap::Capability for #ident {
            const KEY: &'static str = #key;
            const NAME: &'static str = #name;
            const KIND: ::soc::machine::Kind = ::soc::machine::Kind::#kind;
            const DOC: &'static str = #doc;
            const DEVICE: Option<&'static str> = #device;
        }

        impl #ident {
            #(#decls)*

            pub const REGISTERS: &'static [::soc::machine::Register] = &[#(#rows),*];

            /// Register this device's window; a composite device calls its children with `t`.
            pub const fn init<W: ::soc::cap::Window>(t: &mut ::soc::cap::Table) {
                let _ = t.region::<Self>(W::BASE, W::SIZE, Self::REGISTERS);
            }

            /// For a capability whose Spade module is a board fact (memory), not a device fact.
            pub const fn init_device<W: ::soc::cap::Window>(
                t: &mut ::soc::cap::Table,
                device: Option<&'static str>,
            ) {
                let r = t.region::<Self>(W::BASE, W::SIZE, Self::REGISTERS);
                r.device = device;
            }
        }
    })
}

/// `kind = Ram` (default `Mmio`), `spade = "timer::timer"` (default: no module).
fn args(attr: TokenStream2) -> syn::Result<(String, Option<syn::LitStr>)> {
    let mut kind = "Mmio".to_string();
    let mut spade = None;
    if attr.is_empty() {
        return Ok((kind, spade));
    }
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(attr)?;
    for meta in metas {
        match &meta {
            Meta::NameValue(nv) if nv.path.is_ident("kind") => {
                if let syn::Expr::Path(path) = &nv.value {
                    kind = path
                        .path
                        .get_ident()
                        .ok_or_else(|| syn::Error::new_spanned(&nv.value, "expected Mmio or Ram"))?
                        .to_string();
                } else {
                    return Err(syn::Error::new_spanned(&nv.value, "expected Mmio or Ram"));
                }
            }
            Meta::NameValue(nv) if nv.path.is_ident("spade") => {
                if let syn::Expr::Lit(syn::ExprLit {
                    lit: Lit::Str(lit), ..
                }) = &nv.value
                {
                    spade = Some(lit.clone());
                } else {
                    return Err(syn::Error::new_spanned(
                        &nv.value,
                        "expected a string module path",
                    ));
                }
            }
            other => return Err(syn::Error::new_spanned(other, "unknown device argument")),
        }
    }
    if kind != "Mmio" && kind != "Ram" {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "kind must be Mmio or Ram",
        ));
    }
    Ok((kind, spade))
}

fn width(ty: &Type) -> syn::Result<u32> {
    let Type::Path(path) = ty else {
        return Err(syn::Error::new_spanned(ty, "a register must be u8, u16, u32 or u64"));
    };
    match path.path.get_ident().map(|i| i.to_string()).as_deref() {
        Some("u8") => Ok(8),
        Some("u16") => Ok(16),
        Some("u32") => Ok(32),
        Some("u64") => Ok(64),
        _ => Err(syn::Error::new_spanned(
            ty,
            "a register must be u8, u16, u32 or u64",
        )),
    }
}

fn access(field: &Field) -> syn::Ident {
    let access = field
        .attrs
        .iter()
        .find_map(|a| {
            if a.path().is_ident("ro") {
                Some("Ro")
            } else if a.path().is_ident("wo") {
                Some("Wo")
            } else {
                None
            }
        })
        .unwrap_or("Rw");
    syn::Ident::new(access, proc_macro2::Span::call_site())
}

fn at(field: &Field) -> syn::Result<Option<u32>> {
    for attr in &field.attrs {
        if !attr.path().is_ident("at") {
            continue;
        }
        let Meta::List(list) = &attr.meta else {
            return Err(syn::Error::new_spanned(attr, "expected #[at(0x..)]"));
        };
        let lit: syn::LitInt = syn::parse2(list.tokens.clone())?;
        return Ok(Some(number(&lit)?));
    }
    Ok(None)
}

fn number(lit: &syn::LitInt) -> syn::Result<u32> {
    let text = lit.to_string();
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let value = if let Some(hex) = digits.strip_prefix("0x") {
        u32::from_str_radix(hex, 16)
    } else if let Some(bin) = digits.strip_prefix("0b") {
        u32::from_str_radix(bin, 2)
    } else {
        digits.parse()
    };
    value.map_err(|_| syn::Error::new_spanned(lit, "expected an integer offset"))
}

fn strip(fields: &mut Fields) {
    let strip = |attrs: &mut Vec<syn::Attribute>| {
        attrs.retain(|a| !(a.path().is_ident("at") || a.path().is_ident("ro") || a.path().is_ident("wo")));
    };
    match fields {
        Fields::Named(named) => named.named.iter_mut().for_each(|f| strip(&mut f.attrs)),
        Fields::Unnamed(unnamed) => unnamed.unnamed.iter_mut().for_each(|f| strip(&mut f.attrs)),
        Fields::Unit => {}
    }
}

fn doc_line(attrs: &[syn::Attribute]) -> Option<String> {
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: Lit::Str(text), ..
            }) = &nv.value
            {
                let line = text.value();
                let line = line.trim();
                let line = line.strip_suffix('.').unwrap_or(line).trim_end();
                if !line.is_empty() {
                    return Some(line.to_string());
                }
            }
        }
    }
    None
}

/// The whole doc comment, lines joined, for the docs page.
fn doc_text(attrs: &[syn::Attribute]) -> String {
    let mut parts = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: Lit::Str(text), ..
            }) = &nv.value
            {
                let line = text.value();
                let line = line.trim();
                if !line.is_empty() {
                    parts.push(line.to_string());
                }
            }
        }
    }
    parts.join(" ")
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}
