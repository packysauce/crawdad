//! The control registers this machine touches, generated from the database's `csr/*.yaml`.
//!
//! A CSR field is an offset and a width — the same two numbers `hal::Field` carries — and they were
//! being typed by hand: `mstatus.MIE = 1 << 3`, `mie.MTIE = 1 << 7`, `mtvec`'s mode in the low two
//! bits. Every one of those is a line in the database, with `location: 3` or `location: 1-0` or a
//! width-specific `location_rv32`/`location_rv64` pair for the bits that move between XLENs.
//!
//! What comes out is one module per CSR: its `ADDRESS`, and one `Located` per field. `Located`
//! carries the two widths separately because the specification does — `mcause.INT` is bit 31 on RV32
//! and bit 63 on RV64, and a machine that reads one as the other reports an interrupt it never took.

use std::fmt::Write as _;
use std::path::Path;

/// Where a field sits, per XLEN. `None` means the field does not exist at that width.
pub struct Located {
    pub rv32: Option<(u8, u8)>,
    pub rv64: Option<(u8, u8)>,
}

/// One field of one register.
pub struct Field {
    pub name: String,
    pub doc: String,
    pub located: Located,
}

/// One register.
pub struct Csr {
    pub name: String,
    pub address: u16,
    pub fields: Vec<Field>,
}

/// `location: 3`, `location: 1-0`, or a `msb: 4` / `lsb: 3` pair. Returns `(offset, width)`.
fn location_msb_lsb(value: &str) -> Option<(u8, u8)> {
    let value = value.trim().trim_matches('"');
    let (msb, lsb) = match value.split_once('-') {
        Some((msb, lsb)) => (msb.parse::<u8>().ok()?, lsb.parse::<u8>().ok()?),
        None => {
            let bit = value.parse::<u8>().ok()?;
            (bit, bit)
        }
    };
    Some((lsb, msb - lsb + 1))
}

/// Read one CSR definition.
pub fn read(path: &Path) -> Option<Csr> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));

    let mut name = String::new();
    let mut address = None;
    let mut fields: Vec<Field> = Vec::new();
    let mut in_fields = false;
    // The field being filled in, and the last property key seen for it.
    let mut current: Option<usize> = None;
    let mut msb: Option<u8> = None;
    let mut lsb: Option<u8> = None;
    let mut rv32 = None;
    let mut rv64 = None;
    let mut doc = String::new();

    let flush = |fields: &mut Vec<Field>,
                 current: &mut Option<usize>,
                 msb: &mut Option<u8>,
                 lsb: &mut Option<u8>,
                 rv32: &mut Option<(u8, u8)>,
                 rv64: &mut Option<(u8, u8)>,
                 doc: &mut String| {
        if let Some(at) = current.take() {
            // A `msb`/`lsb` pair is the other spelling of `location`.
            if let (Some(high), Some(low)) = (*msb, *lsb) {
                if rv32.is_none() {
                    rv32.replace((low, high - low + 1));
                }
                if rv64.is_none() {
                    rv64.replace((low, high - low + 1));
                }
            }
            fields[at].located = Located {
                rv32: *rv32,
                rv64: *rv64,
            };
            fields[at].doc = doc.clone();
        }
        *msb = None;
        *lsb = None;
        *rv32 = None;
        *rv64 = None;
        doc.clear();
    };

    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        match indent {
            0 => {
                if let Some(rest) = trimmed.strip_prefix("name: ") {
                    name = rest.trim().to_string();
                } else if let Some(rest) = trimmed.strip_prefix("address: ") {
                    let rest = rest.trim();
                    address = u16::from_str_radix(rest.trim_start_matches("0x"), 16).ok();
                } else if trimmed == "fields:" {
                    in_fields = true;
                }
            }
            2 if in_fields => {
                // A field name, at `  NAME:`.
                flush(
                    &mut fields, &mut current, &mut msb, &mut lsb, &mut rv32, &mut rv64, &mut doc,
                );
                if let Some(field_name) = trimmed.strip_suffix(':') {
                    if field_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        fields.push(Field {
                            name: field_name.to_string(),
                            doc: String::new(),
                            located: Located {
                                rv32: None,
                                rv64: None,
                            },
                        });
                        current = Some(fields.len() - 1);
                    }
                }
            }
            4 => {
                let (key, value) = match trimmed.split_once(':') {
                    Some((key, value)) => (key, value.trim()),
                    None => continue,
                };
                match key {
                    "location" => {
                        if let Some(at) = location_msb_lsb(value) {
                            rv32 = Some(at);
                            rv64 = Some(at);
                        }
                    }
                    "location_rv32" => rv32 = location_msb_lsb(value),
                    "location_rv64" => rv64 = location_msb_lsb(value),
                    "msb" => msb = value.parse().ok(),
                    "lsb" => lsb = value.parse().ok(),
                    "long_name" => doc = value.trim_matches('"').to_string(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    flush(&mut fields, &mut current, &mut msb, &mut lsb, &mut rv32, &mut rv64, &mut doc);

    let address = address?;
    // A field with no location in either width is a computed property, not a bit range.
    fields.retain(|field| field.located.rv32.is_some() || field.located.rv64.is_some());
    Some(Csr {
        name,
        address,
        fields,
    })
}

/// Emit one module per CSR.
pub fn emit(out: &mut String, csr: &Csr) {
    writeln!(out, "/// `{}` — one module per register, generated from `spec/udb/csr`.", csr.name).unwrap();
    writeln!(out, "pub mod {} {{", csr.name).unwrap();
    writeln!(out, "    use super::Located;").unwrap();
    writeln!(out, "    /// The CSR number, as `csrr`/`csrw` take it.").unwrap();
    writeln!(out, "    pub const ADDRESS: u16 = {:#05x};", csr.address).unwrap();
    for field in &csr.fields {
        if !field.doc.is_empty() {
            writeln!(out, "    /// {}", field.doc.replace('\n', " ")).unwrap();
        }
        let side = |location: Option<(u8, u8)>| match location {
            Some((offset, width)) => format!("Some(({offset}, {width}))"),
            None => "None".to_string(),
        };
        // The name is the database's, so it is used as-is even when it is not SCREAMING_CASE
        // (`misa.Bank`); a rename here would be a second spelling for one field.
        writeln!(
            out,
            "    #[allow(non_upper_case_globals)]\n    pub const {}: Located = Located {{ rv32: {}, rv64: {} }};",
            field.name,
            side(field.located.rv32),
            side(field.located.rv64)
        )
        .unwrap();
    }
    writeln!(out, "}}\n").unwrap();
}
