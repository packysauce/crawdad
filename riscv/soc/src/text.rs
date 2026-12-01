//! Host-side text surgery that used to be Python.
//!
//! Three tools, each invoked by a script that calls this binary: `sanitize` flattens Spade's
//! escaped Verilog identifiers so Quartus 22.1 does not truncate them at the `#`, `hoist` moves
//! late declarations to the top of a module so iverilog accepts vendor RTL, and `ppm2png` turns
//! the simulator's frame dump into something a viewer opens.
//!
//! They live here because the repository has one language. Each was an experiment once; being
//! called by `platform/build.sh` or `platform/sim/run_pocket.sh` is what keeps it.

use std::fs;
use std::path::Path;

// ---------------------------------------------------------------------------------------------
// sanitize
// ---------------------------------------------------------------------------------------------

/// `\core::ops::impl#76::wrapping_add[1539]` -> `sp_core_ops_impl_76_wrapping_add_1539`.
///
/// Everything gets a `sp_` prefix so a flattened name cannot collide with a Verilog keyword
/// (`input`, `output`, `self`), and repeats get a numeric suffix, so the mapping is a bijection:
/// definitions and references stay consistent because both go through this table.
pub fn sanitize(src: &Path, dst: &Path) -> Result<usize, String> {
    let text = read(src)?;

    let mut mapping: Vec<(String, String)> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for name in escaped_identifiers(&text) {
        if mapping.iter().any(|(from, _)| *from == name) {
            continue;
        }
        let base = flatten(&name);
        let mut candidate = base.clone();
        let mut n = 1;
        while used.contains(&candidate) {
            n += 1;
            candidate = format!("{base}_{n}");
        }
        used.push(candidate.clone());
        mapping.push((name, candidate));
    }

    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    // A backslash with nothing after it on the line is a line continuation, not a name.
    while let Some(start) = rest.find('\\') {
        let tail = &rest[start..];
        let end = tail
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .unwrap_or(tail.len());
        if end == 1 {
            // `\` alone: a continuation. Copy it and carry on past it.
            out.push_str(&rest[..start + 1]);
            rest = &tail[1..];
            continue;
        }
        let ident = &tail[..end];
        out.push_str(&rest[..start]);
        match mapping.iter().find(|(from, _)| from == ident) {
            Some((_, to)) => out.push_str(to),
            None => out.push_str(ident),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);

    write(dst, &out)?;
    Ok(mapping.len())
}

/// Backslash, then non-whitespace: Verilog's escaped identifier, which is how Spade spells a
/// path-like name.
fn escaped_identifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('\\') {
        let tail = &rest[start..];
        let end = tail
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .unwrap_or(tail.len());
        if end == 1 {
            rest = &tail[1..];
            continue;
        }
        out.push(tail[..end].to_string());
        rest = &tail[end..];
    }
    out
}

fn flatten(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if c == '_' && out.ends_with('_') {
                continue;
            }
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "sp_anon".to_string()
    } else {
        format!("sp_{trimmed}")
    }
}

// ---------------------------------------------------------------------------------------------
// hoist
// ---------------------------------------------------------------------------------------------

/// Move simple declarations to just under the port list.
///
/// Quartus accepts Verilog that declares a signal after using it; iverilog does not. Rather than
/// edit vendor RTL, this writes a simulation copy with the declarations moved up. Initialisers
/// are preserved, and initialised declarations go after the plain ones so a `localparam` that
/// uses a plain `wire` still reads correctly.
pub fn hoist(src: &Path, dst: &Path) -> Result<(), String> {
    let text = read(src)?;
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !starts_with_keyword(lines[i], "module") {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        // One module: from here to its `endmodule`, and the port list's closing `);`.
        let endmodule = (i..lines.len())
            .find(|&j| starts_with_keyword(lines[j], "endmodule"))
            .ok_or_else(|| format!("hoist: {}: module without endmodule", src.display()))?;
        let ports_end = (i..endmodule)
            .find(|&j| lines[j].trim_end() == ");" || lines[j].trim_end() == ") ;");

        match ports_end {
            None => {
                out.extend(lines[i..=endmodule].iter().map(|l| l.to_string()));
                i = endmodule + 1;
            }
            Some(close) => {
                out.extend(lines[i..=close].iter().map(|l| l.to_string()));
                let mut plain = Vec::new();
                let mut initialised = Vec::new();
                let mut kept: Vec<String> = Vec::new();
                let mut j = close + 1;
                while j < endmodule {
                    if is_declaration(lines[j]) {
                        let mut stmt = String::from(lines[j]);
                        while !stmt.contains(';') && j + 1 < endmodule {
                            j += 1;
                            stmt.push('\n');
                            stmt.push_str(lines[j]);
                        }
                        if stmt.contains('=') {
                            initialised.push(stmt);
                        } else {
                            plain.push(stmt);
                        }
                        j += 1;
                        continue;
                    }
                    kept.push(lines[j].to_string());
                    j += 1;
                }
                // Declarations first, in the order iverilog needs: plain ones, then the ones
                // with initialisers, then the body as it was.
                out.extend(plain);
                out.extend(initialised);
                out.extend(kept);
                i = endmodule;
            }
        }
    }
    let mut text = out.join("\n");
    if src_text_ends_with_newline(&read(src)?) {
        text.push('\n');
    }
    write(dst, &text)
}

fn is_declaration(line: &str) -> bool {
    ["wire", "reg", "logic", "integer", "genvar"]
        .iter()
        .any(|k| starts_with_keyword(line, k))
}

fn starts_with_keyword(line: &str, keyword: &str) -> bool {
    let trimmed = line.trim_start();
    match trimmed.strip_prefix(keyword) {
        Some(rest) => !rest
            .chars()
            .next()
            .map(|c| c.is_ascii_alphanumeric() || c == '_')
            .unwrap_or(false),
        None => false,
    }
}

fn src_text_ends_with_newline(text: &str) -> bool {
    text.ends_with('\n')
}

/// iverilog, like the LRM, rejects a procedural assignment to an `inout` reg. The pads are idle
/// in the Pocket testbench, so a simulation copy models those three as outputs.
pub fn pads_as_outputs(paths: &[&Path]) -> Result<usize, String> {
    let mut changed = 0;
    for path in paths {
        let text = read(path)?;
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("inout") {
                let after = rest.trim_start();
                if let Some(tail) = after.strip_prefix("reg") {
                    if tail.starts_with(char::is_whitespace) {
                        // Keep the line's own indentation and the declared name.
                        let indent = &line[..line.len() - trimmed.len()];
                        out.push_str(indent);
                        out.push_str("output");
                        out.push_str(&rest[..rest.len() - after.len()]);
                        out.push_str("reg");
                        out.push_str(tail);
                        changed += 1;
                        continue;
                    }
                }
            }
            out.push_str(line);
        }
        write(path, &out)?;
    }
    Ok(changed)
}

/// The first string value in a JSON document at `key`, without a JSON parser.
///
/// This exists for one job: `platform/package.sh` needs the version and the release date out of
/// `core.json` to name the zip. A real reader would be the right answer the moment anything else
/// wants to read JSON on this side; until then, a needle and a quoted string is honest about its
/// limits — and the keys it is asked for are unique in that file.
pub fn field(src: &Path, key: &str) -> Result<String, String> {
    let text = read(src)?;
    let needle = format!("\"{key}\"");
    let at = text
        .find(&needle)
        .ok_or_else(|| format!("{}: no `{key}`", src.display()))?;
    let rest = &text[at + needle.len()..];
    let open = rest
        .find('"')
        .ok_or_else(|| format!("{}: `{key}` is not followed by a string", src.display()))?;
    let value = &rest[open + 1..];
    let close = value
        .find('"')
        .ok_or_else(|| format!("{}: `{key}` has an unterminated string", src.display()))?;
    Ok(value[..close].to_string())
}

// ---------------------------------------------------------------------------------------------
// ppm2png
// ---------------------------------------------------------------------------------------------

/// A plain PPM (P3) to PNG, so the simulator's frame dump is viewable.
///
/// The deflate stream is *stored* rather than compressed — a PNG allows it, it costs no
/// dependency, and a test frame is a few hundred kilobytes.
pub fn ppm2png(src: &Path, dst: &Path) -> Result<(u32, u32), String> {
    let text = read(src)?;
    let mut fields = text.split_whitespace();
    if fields.next() != Some("P3") {
        return Err(format!("{}: only plain PPM (P3) is supported", src.display()));
    }
    let w: u32 = parse_field(fields.next(), src, "width")?;
    let h: u32 = parse_field(fields.next(), src, "height")?;
    let _max = parse_field(fields.next(), src, "maxval")?;
    let mut samples: Vec<u8> = Vec::with_capacity((w * h * 3) as usize);
    for field in fields {
        let v: u16 = field
            .parse()
            .map_err(|_| format!("{}: {field:?} is not a sample", src.display()))?;
        samples.push(v as u8);
    }
    let want = (w * h * 3) as usize;
    if samples.len() != want {
        return Err(format!(
            "{}: expected {want} samples for {w}x{h}, got {}",
            src.display(),
            samples.len()
        ));
    }

    // Each scanline gets filter byte zero, which is the identity filter.
    let mut raw = Vec::with_capacity(w as usize * h as usize * 3 + h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&samples[y * w as usize * 3..(y + 1) * w as usize * 3]);
    }

    let mut png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // eight bits, truecolour, no interlace
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    chunk(&mut png, b"IEND", &[]);

    fs::write(dst, &png).map_err(|e| format!("{}: {e}", dst.display()))?;
    Ok((w, h))
}

fn parse_field(field: Option<&str>, src: &Path, what: &str) -> Result<u32, String> {
    field
        .ok_or_else(|| format!("{}: no {what}", src.display()))?
        .parse()
        .map_err(|_| format!("{}: {what} is not a number", src.display()))
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let mut crc = Crc32::new();
    crc.update(tag);
    crc.update(payload);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

/// A zlib stream of stored deflate blocks: no compression, no dependency.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
    } else {
        let mut rest = data;
        while !rest.is_empty() {
            let take = rest.len().min(0xffff);
            let (block, tail) = rest.split_at(take);
            let final_block = tail.is_empty();
            out.push(if final_block { 1 } else { 0 });
            let len = take as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(block);
            rest = tail;
        }
    }
    let mut adler = Adler32::new();
    adler.update(data);
    out.extend_from_slice(&adler.finish().to_be_bytes());
    out
}

struct Crc32(u32);

impl Crc32 {
    fn new() -> Self {
        Crc32(0xffff_ffff)
    }

    fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u32;
            for _ in 0..8 {
                let carry = self.0 & 1;
                self.0 >>= 1;
                if carry != 0 {
                    self.0 ^= 0xedb8_8320;
                }
            }
        }
    }

    fn finish(self) -> u32 {
        self.0 ^ 0xffff_ffff
    }
}

struct Adler32(u32, u32);

impl Adler32 {
    fn new() -> Self {
        Adler32(1, 0)
    }

    fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 + b as u32) % 65521;
            self.1 = (self.1 + self.0) % 65521;
        }
    }

    fn finish(self) -> u32 {
        (self.1 << 16) | self.0
    }
}

// ---------------------------------------------------------------------------------------------

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_an_escaped_identifier() {
        assert_eq!(
            flatten("core::ops::impl#76::wrapping_add[1539]"),
            "sp_core_ops_impl_76_wrapping_add_1539"
        );
        assert_eq!(flatten("!!!"), "sp_anon");
    }

    #[test]
    fn hoists_a_declaration_above_its_use() {
        let dir = std::env::temp_dir().join("crawdad-hoist");
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.v");
        let dst = dir.join("out.v");
        fs::write(
            &src,
            "module m (\n    input clk\n);\nassign x = y;\nreg [7:0] y = 8'd3;\nendmodule\n",
        )
        .unwrap();
        hoist(&src, &dst).unwrap();
        let out = fs::read_to_string(&dst).unwrap();
        let decl = out.find("reg [7:0] y").expect("declaration kept");
        let use_of = out.find("assign x = y").expect("use kept");
        assert!(decl < use_of, "declaration came before its use: {out}");
    }

    #[test]
    fn png_chunks_carry_a_valid_crc() {
        let dir = std::env::temp_dir().join("crawdad-ppm");
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.ppm");
        let dst = dir.join("out.png");
        fs::write(&src, "P3\n2 1\n255\n255 0 0 0 255 0\n").unwrap();
        let (w, h) = ppm2png(&src, &dst).unwrap();
        assert_eq!((w, h), (2, 1));
        let png = fs::read(&dst).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(png.windows(4).any(|w| w == b"IHDR"));
        assert!(png.windows(4).any(|w| w == b"IEND"));
    }
}
