//! The two code tables, generated from the database the manual's `mcause` table is rendered from.
//!
//! `spec/udb/exception_code/*.yaml` and `spec/udb/interrupt_code/*.yaml`, each one a `name`, a
//! `num` and a `display_name`. `csr/mcause.yaml` builds the manual's table with a loop over these
//! files (`implemented_exception_codes.sort_by { |code| code.num }`), so this is the specification's
//! own machine-readable form — not a transcription of a rendered table, and not a number anybody
//! here typed.
//!
//! What comes out is one enum per kind, ordered by number, with `num`, `name`, `display_name` and a
//! `from_num` lookup. The machine implements a *subset* — it has no S-mode, no paging and no
//! hypervisor — and the subset is chosen by the caller with `matches!`, not by trimming the enum:
//! a code that exists in the specification should exist in this crate, whether or not this core can
//! raise it, because the alternative is a number appearing in a `match` arm somewhere.

use std::fmt::Write as _;
use std::path::Path;

/// One row of either table.
pub struct Code {
    pub name: String,
    pub num: u32,
    pub display_name: String,
}

/// Read one directory of code definitions, sorted by number.
pub fn read_directory(directory: &Path) -> Vec<Code> {
    let mut codes = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .unwrap_or_else(|e| panic!("{}: {e}", directory.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("yaml"))
        .collect();
    entries.sort();
    for path in entries {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let field = |key: &str| -> Option<String> {
            text.lines()
                .find_map(|line| line.strip_prefix(&format!("{key}: ")))
                .map(|value| value.trim().trim_matches('"').to_string())
        };
        let name = field("name").unwrap_or_else(|| panic!("{}: no name", path.display()));
        let num: u32 = field("num")
            .unwrap_or_else(|| panic!("{}: no num", path.display()))
            .parse()
            .unwrap_or_else(|e| panic!("{}: num: {e}", path.display()));
        let display_name = field("display_name").unwrap_or_else(|| name.clone());
        codes.push(Code {
            name,
            num,
            display_name,
        });
    }
    assert!(!codes.is_empty(), "{}: no codes", directory.display());
    codes.sort_by_key(|code| code.num);
    codes
}

/// Emit one enum and its impls.
pub fn emit(out: &mut String, enum_name: &str, codes: &[Code], doc: &str) {
    writeln!(out, "/// {doc}").unwrap();
    writeln!(out, "///").unwrap();
    writeln!(out, "/// Generated from `spec/udb/*_code/*.yaml` — the files the manual's `mcause` table is").unwrap();
    writeln!(out, "/// rendered from — so the numbers are the specification's, not a transcription.").unwrap();
    writeln!(out, "#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]").unwrap();
    writeln!(out, "#[repr(u32)]").unwrap();
    writeln!(out, "pub enum {enum_name} {{").unwrap();
    for code in codes {
        writeln!(out, "    /// {} — `{}`", code.display_name, code.num).unwrap();
        writeln!(out, "    {} = {},", code.name, code.num).unwrap();
    }
    writeln!(out, "}}\n").unwrap();

    writeln!(out, "impl {enum_name} {{").unwrap();
    writeln!(out, "    /// Every code the specification defines, in numeric order.").unwrap();
    writeln!(out, "    pub const ALL: &'static [{}] = &[", enum_name).unwrap();
    for code in codes {
        writeln!(out, "        {enum_name}::{},", code.name).unwrap();
    }
    writeln!(out, "    ];\n").unwrap();
    writeln!(out, "    /// The code, as `mcause` reports it.").unwrap();
    writeln!(out, "    pub const fn num(self) -> u32 {{").unwrap();
    writeln!(out, "        self as u32").unwrap();
    writeln!(out, "    }}\n").unwrap();
    writeln!(out, "    /// The specification's short name, as the database spells it.").unwrap();
    writeln!(out, "    pub const fn name(self) -> &'static str {{").unwrap();
    writeln!(out, "        match self {{").unwrap();
    for code in codes {
        writeln!(out, "            {enum_name}::{} => \"{}\",", code.name, code.name).unwrap();
    }
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}\n").unwrap();
    writeln!(out, "    /// The specification's display name — the words the manual's table uses.").unwrap();
    writeln!(out, "    pub const fn display_name(self) -> &'static str {{").unwrap();
    writeln!(out, "        match self {{").unwrap();
    for code in codes {
        writeln!(
            out,
            "            {enum_name}::{} => \"{}\",",
            code.name, code.display_name
        )
        .unwrap();
    }
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}\n").unwrap();
    writeln!(out, "    /// The code with this number, if the specification defines one.").unwrap();
    writeln!(out, "    pub const fn from_num(num: u32) -> Option<{}> {{", enum_name).unwrap();
    writeln!(out, "        match num {{").unwrap();
    for code in codes {
        writeln!(out, "            {} => Some({enum_name}::{}),", code.num, code.name).unwrap();
    }
    writeln!(out, "            _ => None,").unwrap();
    writeln!(out, "        }}").unwrap();
    writeln!(out, "    }}").unwrap();
    writeln!(out, "}}\n").unwrap();
}
