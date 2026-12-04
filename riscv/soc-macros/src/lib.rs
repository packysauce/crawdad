//! `#[device]`: a register struct that emits its own capability and `const fn init`.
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
            pub const fn init<W: ::soc::cap::Window>(
                t: &mut ::soc::cap::Table,
                rights: ::soc::machine::Rights,
            ) -> &mut ::soc::machine::Region {
                let r = t.region::<Self>(W::BASE, W::SIZE, Self::REGISTERS);
                r.rights = Some(rights);
                r
            }

            /// For a capability whose Spade module is a board fact (memory), not a device fact.
            pub const fn init_device<'a, W: ::soc::cap::Window>(
                t: &'a mut ::soc::cap::Table,
                rights: ::soc::machine::Rights,
                device: Option<&'static str>,
            ) -> &'a mut ::soc::machine::Region {
                let r = t.region::<Self>(W::BASE, W::SIZE, Self::REGISTERS);
                r.rights = Some(rights);
                r.device = device;
                r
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

/// `#[machine]`: a module of owned-value transitions that also knows its own graph.
///
/// The states are types and a transition consumes one and returns its successor, so the only
/// edge you can write is one the compiler already allows:
///
/// ```ignore
/// #[machine]
/// mod core {
///     impl Fetch {
///         fn advance(self, c: &Ctx) -> After<Fetch, Fetched> { … }
///     }
/// }
/// ```
///
/// Rust erases types at monomorphisation, so an emitter has nothing to walk. This reads the
/// signatures and emits `EDGES` beside the module: `(from, to, method)`, one row per successor a
/// transition can return. The table is *derived*, never authored — which is the difference
/// between a graph that cannot be wrong and a graph that is merely correct today.
///
/// What it does not recover is the *guard*: which condition chose that successor is a runtime
/// expression inside the body, and Rust has no way to hand it back. A guard that has to become a
/// Spade `if` has to be written in a vocabulary that can be both.
#[proc_macro_attribute]
pub fn machine(attr: TokenStream, item: TokenStream) -> TokenStream {
    let module = parse_macro_input!(item as syn::ItemMod);
    let trace = attr.to_string().trim() == "trace";
    match machine_expand(&module, trace) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn machine_expand(module: &syn::ItemMod, trace: bool) -> syn::Result<TokenStream2> {
    let mut edges: Vec<(String, String, String)> = Vec::new();
    // `#[machine(trace)]` spends one attribute per transition, so nobody has to remember to put
    // one on the eighth. `skip_all` because a state is owned and has no `Debug` worth printing;
    // the span's *name* is the transition, which is what a timeline wants.
    let mut reemitted = module.clone();
    if let Some((_, items)) = &mut reemitted.content {
        for item in items {
            let syn::Item::Impl(block) = item else { continue };
            let syn::Type::Path(owner) = &*block.self_ty else { continue };
            let from = owner.path.segments.last().unwrap().ident.to_string();
            for member in &mut block.items {
                let syn::ImplItem::Fn(function) = member else { continue };
                if trace {
                    let name = function.sig.ident.to_string();
                    function.attrs.push(syn::parse_quote!(
                        #[tracing::instrument(name = #name, skip_all)]
                    ));
                }
                let syn::ReturnType::Type(_, ty) = &function.sig.output else { continue };
                for to in successors(ty) {
                    edges.push((from.clone(), to, function.sig.ident.to_string()));
                }
            }
        }
    }

    let ident = &module.ident;
    // The states are types for the transitions; the graph needs values. The enum is a projection
    // of the impl targets and their successors, so it cannot list a state the machine does not
    // have — and it is not written down anywhere.
    let mut names: Vec<String> = Vec::new();
    for (from, to, _) in &edges {
        for name in [from, to] {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    let variants = names.iter().map(|name| syn::Ident::new(name, ident.span()));
    // A one-successor `After<A>` reports `A` twice; the graph is a set of edges.
    edges.dedup();
    let rows = edges.iter().map(|(from, to, method)| {
        let from = syn::Ident::new(from, ident.span());
        let to = syn::Ident::new(to, ident.span());
        quote!((State::#from, State::#to, #method))
    });
    // The rows go *inside* the module, beside the impls they were read from.
    let states: syn::Item = syn::parse_quote! {
        /// Every state the transitions mention, in the order they first appear.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum State { #(#variants),* }
    };
    let graph: syn::Item = syn::parse_quote! {
        /// The graph, read off the transition signatures. Derived, so it cannot name an edge the
        /// type checker would refuse.
        pub const EDGES: &'static [(State, State, &'static str)] = &[#(#rows),*];
    };
    if let Some((_, items)) = &mut reemitted.content {
        items.push(states);
        items.push(graph);
    } else {
        return Err(syn::Error::new(ident.span(), "#[machine] needs a module with a body"));
    }
    Ok(quote!(#reemitted))
}

/// `After<A, B>` is `A` or `B`; `After<A>` is `A` alone. Anything else is not a transition.
fn successors(ty: &syn::Type) -> Vec<String> {
    let syn::Type::Path(path) = ty else { return Vec::new() };
    let segment = path.path.segments.last().expect("a return type");
    if segment.ident != "After" {
        return Vec::new();
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return Vec::new();
    };
    args.args
        .iter()
        .filter_map(|arg| match arg {
            syn::GenericArgument::Type(syn::Type::Path(path)) => {
                Some(path.path.segments.last()?.ident.to_string())
            }
            _ => None,
        })
        .collect()
}
