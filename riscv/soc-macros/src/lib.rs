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
    let (kind, spade, as_key, pad) = args(attr)?;
    let ident = &item.ident;
    // The capability a device *provides* is not the device. The HiFive's console is a SiFive UART
    // called `Uart`, and the kernel asks for `console`; `provides = "console"` is that sentence.
    let key = as_key.unwrap_or_else(|| snake(&ident.to_string()));
    let name = doc_line(&item.attrs).unwrap_or_else(|| ident.to_string());
    let doc = doc_text(&item.attrs);
    let kind = syn::Ident::new(&kind, ident.span());
    let device = match spade {
        Some(path) => quote!(Some(#path)),
        None => quote!(None),
    };
    // A device whose entity takes the carrier's pad word as well as the bus. Nothing else on the
    // bus gets an input that is not on the bus, so this is a flag rather than a port list.
    let pad = quote!(#pad);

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
                r.pad = #pad;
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
                r.pad = #pad;
                r
            }
        }
    })
}

/// `kind = Ram` (default `Mmio`), `spade = "timer::timer"` (default: no module),
/// `provides = "console"` (default: the struct's name), `pad` (the entity also takes the carrier's
/// pad word).
fn args(attr: TokenStream2) -> syn::Result<(String, Option<syn::LitStr>, Option<String>, bool)> {
    let mut kind = "Mmio".to_string();
    let mut spade = None;
    let mut as_key = None;
    let mut pad = false;
    if attr.is_empty() {
        return Ok((kind, spade, as_key, pad));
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
            Meta::NameValue(nv) if nv.path.is_ident("provides") => {
                if let syn::Expr::Lit(syn::ExprLit {
                    lit: Lit::Str(lit), ..
                }) = &nv.value
                {
                    as_key = Some(lit.value());
                } else {
                    return Err(syn::Error::new_spanned(
                        &nv.value,
                        "expected a string: the capability key this device provides",
                    ));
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
            Meta::Path(path) if path.is_ident("pad") => pad = true,
            other => return Err(syn::Error::new_spanned(other, "unknown device argument")),
        }
    }
    if kind != "Mmio" && kind != "Ram" {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "kind must be Mmio or Ram",
        ));
    }
    Ok((kind, spade, as_key, pad))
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
    // The suffix cannot be found by trimming trailing letters: `0x0c` ends in one. That bug put the
    // HiFive's `rxctrl` at offset **0** instead of 0x0c — a register silently aliased onto another,
    // caught only because two registers may not share an offset. So: find the prefix, then take the
    // digits *of that radix* and stop at the first character that is not one.
    let text = lit.to_string();
    let (body, radix) = if let Some(rest) = text.strip_prefix("0x") {
        (rest, 16)
    } else if let Some(rest) = text.strip_prefix("0b") {
        (rest, 2)
    } else if let Some(rest) = text.strip_prefix("0o") {
        (rest, 8)
    } else {
        (text.as_str(), 10)
    };
    let digits = match body.find(|c: char| !c.is_digit(radix)) {
        Some(end) => &body[..end],
        None => body,
    };
    u32::from_str_radix(digits, radix).map_err(|e| {
        syn::Error::new_spanned(lit, format!("expected an integer offset, not {text}: {e}"))
    })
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

/// `#[machine]`: a state machine that knows its own graph.
///
/// The state is a value — it *is* the register — and the transition is one exhaustive `match`, so
/// a state added to the enum is a compile error in every arm:
///
/// ```ignore
/// #[machine]
/// pub fn next(state: State, c: &Ctx) -> State {
///     match state {
///         State::Fetch => if c.fetch_fault { State::Fetch }
///                         else if c.ready { State::Act }
///                         else { State::Fetched },
///         …
///     }
/// }
/// ```
///
/// The attribute reads the arms and writes `EDGES` beside the function: one row per state an arm
/// can return. The table is *derived*, so it cannot drift from the match — which is the whole
/// point, because the emitter reads the table and the hardware runs the match.
///
/// An enum rather than an owned-value typestate on purpose: typestate erases the state at
/// monomorphisation, and a state you cannot read is one you cannot emit, simulate, trace or draw.
///
/// `typestate::RULES` no longer uses this. The match gave the graph, but not the *order* of the
/// arms — and rendering the transition needs the order, because `Act` tests `faulting` before
/// `memory` and swapping them is a different machine with the same edges. So the table became the
/// source and `next` evaluates it, which leaves this macro for a machine whose graph is all
/// anybody wants.
#[proc_macro_attribute]
pub fn machine(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as syn::ItemFn);
    match machine_expand(&function) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn machine_expand(function: &syn::ItemFn) -> syn::Result<TokenStream2> {
    let mut edges: Vec<(String, String)> = Vec::new();
    for statement in &function.block.stmts {
        if let syn::Stmt::Expr(syn::Expr::Match(matched), _) = statement {
            for arm in &matched.arms {
                let Some(from) = pattern_state(&arm.pat) else { continue };
                // The body only: the pattern names where the arm *starts*, and scanning it too
                // would add a self-edge to every state.
                let body = &arm.body;
                for to in states_in(&quote!(#body)) {
                    if !edges.contains(&(from.clone(), to.clone())) {
                        edges.push((from.clone(), to));
                    }
                }
            }
        }
    }
    if edges.is_empty() {
        return Err(syn::Error::new(
            function.sig.ident.span(),
            "#[machine] needs a `match` over the state enum",
        ));
    }
    let ident = function.sig.ident.to_string();
    let rows = edges
        .iter()
        .map(|(from, to)| {
            let from = syn::Ident::new(from, function.sig.ident.span());
            let to = syn::Ident::new(to, function.sig.ident.span());
            quote!((State::#from, State::#to, #ident))
        })
        .collect::<Vec<_>>();
    Ok(quote! {
        #function

        /// Every state the transition can return, read out of the `match` it was derived from.
        pub const EDGES: &'static [(State, State, &'static str)] = &[#(#rows),*];
    })
}

/// The state an arm's pattern names: `State::Fetch`.
fn pattern_state(pattern: &syn::Pat) -> Option<String> {
    match pattern {
        syn::Pat::Path(path) => Some(path.path.segments.last()?.ident.to_string()),
        syn::Pat::Or(or) => or.cases.iter().find_map(pattern_state),
        _ => None,
    }
}

/// Every `State::X` in a token stream, at any depth.
fn states_in(tokens: &proc_macro2::TokenStream) -> Vec<String> {
    let trees: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
    let mut out = Vec::new();
    for window in trees.windows(4) {
        let [
            proc_macro2::TokenTree::Ident(state),
            proc_macro2::TokenTree::Punct(colon),
            proc_macro2::TokenTree::Punct(colon2),
            proc_macro2::TokenTree::Ident(name),
        ] = window
        else {
            continue;
        };
        if *state == "State" && colon.as_char() == ':' && colon2.as_char() == ':' {
            let name = name.to_string();
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    for tree in trees {
        if let proc_macro2::TokenTree::Group(group) = tree {
            for name in states_in(&group.stream()) {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}
