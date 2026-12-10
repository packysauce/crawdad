//! A board's device tree, read as a table.
//!
//! `riscv-plic-spec` gave the controller's registers; this gives the *board* — which part is at
//! which address, how big its window is, and which controller source it raises. For the FU540 it is
//! the only machine-readable description there is: SiFive publishes a PDF, and Linux's
//! `arch/riscv/boot/dts/sifive/` publishes the same board as a device tree, which is the table the
//! kernel actually boots from. `riscv/soc/spec/dt.sh` fetches the two files.
//!
//! Three properties are all a board row needs, and each has one trap:
//!
//! - `compatible = "sifive,fu540-c000-uart", "sifive,uart0"` — how a node says what it *is*. A node's
//!   name (`serial@10010000`) is an address, which is the fact being checked, so the match is on the
//!   compatible strings and never on the name.
//! - `reg = <0x0 0x10010000 0x0 0x1000>` — two cells of address and two of size, because that is what
//!   the node's parent declares. The counts are arguments here: a reader that assumes one cell each
//!   reads a 64-bit address as a fraction of itself, and a reader that assumes two reads a board
//!   that says `<0x1000>` as address 0 size 0x1000… which happens to look plausible.
//! - `interrupts = <4>` — the controller's number for this part, which is the one number in the row
//!   that no address check can catch.
//!
//! Test-and-tool only: the kernel's build has no allocator and never reads a device tree.

/// A device tree source, as written.
pub struct Dts<'a>(&'a str);

impl<'a> Dts<'a> {
    pub fn new(text: &'a str) -> Self {
        Dts(text)
    }

    /// The body of the node that lists `what` in its `compatible`, or whose name contains it.
    ///
    /// Nested nodes are flattened, so a part is found wherever it is declared — under `soc`, under a
    /// bus, or at the root as `memory` is.
    pub fn find(&self, what: &str) -> Option<&'a str> {
        nodes(self.0)
            .into_iter()
            .find(|(name, body)| name.contains(what) || strings(body, "compatible").iter().any(|c| c.contains(what)))
            .map(|(_, body)| body)
    }

    /// The number the node's parent declares for `#address-cells` and `#size-cells`, if this node
    /// states one itself — the root does, and `soc` does on the FU540.
    pub fn cells_declared(&self, property: &str) -> Option<usize> {
        cells(self.0, property)?.first().map(|&n| n as usize)
    }
}

/// Every node in the text, as `(name, body)` — the body being what is between its braces.
///
/// A node's header is whatever follows the last `;`, `{` or `}` before its opening brace, so
/// `uart0: serial@10010000 {` names it `serial@10010000` and the label is dropped: the label is a
/// local nickname and the unit address is a fact.
fn nodes(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut stack: Vec<(&str, usize)> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                // A string can hold anything, including a brace: skip to its end.
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i += 1;
            }
            b'{' => {
                let header = text[start..i].trim();
                let name = header.rsplit_once(':').map_or(header, |(_, name)| name).trim();
                stack.push((name, i + 1));
            }
            b'}' => {
                if let Some((name, body)) = stack.pop() {
                    out.push((name, &text[body..i]));
                }
            }
            b';' => start = i + 1,
            _ => {}
        }
        i += 1;
    }
    out
}

/// A property's cells, as numbers: what is between `property = <` and the matching `>`.
///
/// `None` when the property is absent or holds something that is not a number — a reference such as
/// `<&plic0 4>` is not a cell, and reading the 4 out of it as though it were would be the mistake
/// this exists to prevent.
pub fn cells(body: &str, property: &str) -> Option<Vec<u64>> {
    let at = property_at(body, property)?;
    let rest = &body[at..];
    let open = rest.find('<')?;
    let close = rest[open..].find('>')? + open;
    let mut out = Vec::new();
    for token in rest[open + 1..close].split_whitespace() {
        out.push(number(token)?);
    }
    Some(out)
}

/// A node's `reg`, split into `(base, size)` by the parent's declared cell counts.
///
/// Each half is a big-endian number of cells, which is why the counts are not optional: the FU540's
/// memory is `<0x0 0x80000000 0x2 0x00000000>`, and that is 8 GiB, not 0x2.
pub fn reg(body: &str, address_cells: usize, size_cells: usize) -> Option<(u64, u64)> {
    let value = cells(body, "reg")?;
    if value.len() < address_cells + size_cells || address_cells == 0 || size_cells == 0 {
        return None;
    }
    let half = |cells: &[u64]| cells.iter().fold(0u64, |big, &cell| (big << 32) | cell);
    Some((
        half(&value[..address_cells]),
        half(&value[address_cells..address_cells + size_cells]),
    ))
}

/// The strings a property is set to, in order: `compatible = "a", "b";` gives `["a", "b"]`.
pub fn strings<'a>(body: &'a str, property: &str) -> Vec<&'a str> {
    let Some(at) = property_at(body, property) else {
        return Vec::new();
    };
    let rest = &body[at..];
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = rest.as_bytes();
    while i < bytes.len() && bytes[i] != b';' {
        if bytes[i] == b'"' {
            let end = rest[i + 1..].find('"').map_or(bytes.len(), |n| i + 1 + n);
            out.push(&rest[i + 1..end]);
            i = end;
        }
        i += 1;
    }
    out
}

/// Where `property`'s value starts, or `None` if there is no such property.
///
/// The name has to be the whole name: `reg` must not answer for `interrupts-extended`'s neighbour
/// `reg`… nor `interrupts` for `interrupts-extended`, which is how a phandle list gets read as a
/// source number.
fn property_at(body: &str, property: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = body[from..].find('=') {
        let eq = from + found;
        let before = body[..eq].trim_end();
        let name = before
            .rsplit_once(|c: char| c.is_whitespace() || c == ';' || c == '{' || c == '}')
            .map_or(before, |(_, name)| name)
            .trim();
        if name == property {
            return Some(eq);
        }
        from = eq + 1;
    }
    None
}

/// One cell: a hex or decimal number, and nothing else. A macro (`RTCCLK_FREQ`) is not a number this
/// reader knows, and saying so is better than reading it as zero.
fn number(token: &str) -> Option<u64> {
    let token = token.trim();
    let (radix, digits) = match token.strip_prefix("0x").or_else(|| token.strip_prefix("0X")) {
        Some(hex) => (16, hex),
        None => (10, token),
    };
    // C suffixes: `1000000ULL` is a number, `RTCCLK_FREQ` is not.
    let digits = digits.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '_');
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    u64::from_str_radix(digits, radix).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of every trap in one document: a label to drop, a string that holds a brace, a
    /// comment, and a parent that declares two cells.
    const FU540: &str = r#"
/ {
	#address-cells = <2>;
	#size-cells = <2>;
	compatible = "sifive,hifive-unleashed-a00", "sifive,fu540-c000";
	soc {
		#address-cells = <2>;
		#size-cells = <2>;
		plic0: interrupt-controller@c000000 {
			compatible = "sifive,fu540-c000-plic", "sifive,plic-1.0.0";
			reg = <0x0 0xc000000 0x0 0x4000000>;
			/* a brace in a comment: { */
			interrupts-extended = <&cpu0_intc 0xffffffff>;
		};
		uart0: serial@10010000 {
			compatible = "sifive,fu540-c000-uart", "sifive,uart0";
			reg = <0x0 0x10010000 0x0 0x1000>;
			interrupt-parent = <&plic0>;
			interrupts = <4>;
			status = "disabled";
		};
	};
};
"#;

    #[test]
    fn a_part_is_found_by_what_it_is_not_by_where_it_is() {
        let dts = Dts::new(FU540);
        let uart = dts.find("sifive,uart0").expect("the UART is in the tree");
        assert!(uart.contains("10010000"), "found the UART's own body");
        assert!(dts.find("sifive,fu540-c000-plic").is_some());
        assert!(dts.find("sifive,fu540-c000-i2c").is_none(), "not in this file");
    }

    /// Two cells of address and two of size, so `0x2` in the high half is 8 GiB.
    #[test]
    fn reg_is_as_many_cells_as_the_parent_declares() {
        let dts = Dts::new(FU540);
        let uart = dts.find("sifive,uart0").unwrap();
        assert_eq!(reg(uart, 2, 2), Some((0x1001_0000, 0x1000)));
        let plic = dts.find("sifive,fu540-c000-plic").unwrap();
        assert_eq!(reg(plic, 2, 2), Some((0x0c00_0000, 0x400_0000)));
        // The same cells read as one cell each are a fraction of the truth, which is the point: the
        // UART becomes a 256 MiB window at address zero.
        assert_eq!(reg(uart, 1, 1), Some((0, 0x1001_0000)));
        assert_eq!(dts.cells_declared("#address-cells"), Some(2));
    }

    /// The source number is the one fact an address check cannot catch.
    #[test]
    fn a_source_is_a_cell_and_a_phandle_list_is_not() {
        let dts = Dts::new(FU540);
        let uart = dts.find("sifive,uart0").unwrap();
        assert_eq!(cells(uart, "interrupts"), Some(vec![4]));
        let plic = dts.find("sifive,fu540-c000-plic").unwrap();
        assert_eq!(cells(plic, "interrupts"), None, "`interrupts-extended` is not `interrupts`");
        assert_eq!(cells(plic, "interrupts-extended"), None, "a phandle is not a number");
    }

    #[test]
    fn a_string_property_is_a_list_and_a_suffix_is_not_a_macro() {
        assert_eq!(number("0x1000"), Some(0x1000));
        assert_eq!(number("1000000ULL"), Some(1_000_000));
        assert_eq!(number("RTCCLK_FREQ"), None);
        assert_eq!(number("&plic0"), None);
        assert_eq!(strings("compatible = \"a\", \"b\";\n", "compatible"), ["a", "b"]);
    }
}
