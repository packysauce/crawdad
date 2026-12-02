//! The carrier's files, rendered from the machine instead of typed beside it.
//!
//! `board/pocket/*.json` is what the carrier reads: a name, a version, a scaler mode, and the
//! `APF_VER_1` magic that appears in every one of them. Half of that used to be a second copy of
//! a fact the machine already stated — `video.json`'s 320x240 were the same two numbers as the
//! counters in `main.spade`, with nothing tying them.
//!
//! So: one model, rendered to eight files. What is *not* here is anything derivable from the
//! table — the resolution comes from `Machine::VIDEO`, the data slots will come from `REGIONS`
//! when there are any. What is here is the packaging: the words a human reads in the core list.
//!
//! **None of it is checked in.** These are build outputs, like the bitstream they sit beside:
//! `soc package` renders them on the way to the zip, and `soc board` renders them by hand.
//! Documentation is not checked in either: the Pages workflow builds it from `make machine`, so a
//! reader reads the site rather than a copy in git that can go stale.

use std::fmt::Write as _;

use soc::Machine;

/// The format every one of these files carries. One constant, seven files: it is a wire version,
/// not a fact about this machine, and it should not be retyped.
pub const APF: &str = "APF_VER_1";

/// The file the carrier loads. Named by `core.json`, produced by `soc bitstream`.
pub const BITSTREAM: &str = "bitstream.rbf_r";

/// What the carrier is told about the core it loads. Prose, so it is stated once, here.
///
/// The APF files call the shipped package a *core* — `core.json`, the `"core"` object, the
/// `Cores/<Author>.<Shortname>/` directory — but this tree already says *core* for the CPU
/// (`riscv/src/core.spade`, `core_top.v`). One word per concept is what the machine/board split
/// is for, so the type is named for what it describes, and the APF spelling survives only in the
/// rendered text, where the format demands it.
pub struct Carrier {
    pub name: &'static str,
    pub shortname: &'static str,
    pub description: &'static str,
    pub author: &'static str,
    pub url: &'static str,
    pub version: &'static str,
    pub date: &'static str,
}

pub const CRAWDAD: Carrier = Carrier {
    name: "pocket-spade",
    shortname: "Spade Test",
    description: "Spade-language video test: scrolling RGB gradient, 320x240 @ 60Hz.",
    author: "Packy",
    url: "https://github.com/packysauce",
    version: env!("CARGO_PKG_VERSION"),
    date: "2026-11-29",
};

/// The seven files, as (path, contents). The caller writes them; nothing here touches the disk.
pub fn files<M: Machine>(p: &Carrier) -> Vec<(&'static str, String)> {
    vec![
        ("core.json", core_json::<M>(p)),
        ("video.json", video_json::<M>()),
        ("audio.json", empty("audio", "")),
        ("data.json", empty("data", r#",
        "data_slots": []"#)),
        ("input.json", empty("input", r#",
        "controllers": []"#)),
        ("interact.json", empty("interact", r#",
        "variables": [],
        "messages": []"#)),
        ("variants.json", empty("variants", r#",
        "variant_list": []"#)),
        ("info.txt", info_txt(p)),
    ]
}

fn empty(section: &str, body: &str) -> String {
    format!(
        "{{\n    \"{section}\": {{\n        \"magic\": \"{APF}\"{body}\n    }}\n}}\n"
    )
}

fn core_json<M: Machine>(p: &Carrier) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "    \"core\": {{");
    let _ = writeln!(out, "        \"magic\": \"{APF}\",");
    let _ = writeln!(out, "        \"metadata\": {{");
    let _ = writeln!(out, "            \"platform_ids\": [\"ex_platform\"],");
    let _ = writeln!(out, "            \"shortname\": \"{}\",", p.shortname);
    let _ = writeln!(out, "            \"description\": \"{}\",", p.description);
    let _ = writeln!(out, "            \"author\": \"{}\",", p.author);
    let _ = writeln!(out, "            \"url\": \"{}\",", p.url);
    let _ = writeln!(out, "            \"version\": \"{}\",", p.version);
    let _ = writeln!(out, "            \"date_release\": \"{}\"", p.date);
    let _ = writeln!(out, "        }},");
    let _ = writeln!(out, "        \"framework\": {{");
    let _ = writeln!(out, "            \"target_product\": \"Analogue Pocket\",");
    let _ = writeln!(out, "            \"version_required\": \"1.1\",");
    let _ = writeln!(out, "            \"sleep_supported\": false,");
    let _ = writeln!(out, "            \"dock\": {{");
    let _ = writeln!(out, "                \"supported\": true,");
    let _ = writeln!(out, "                \"analog_output\": false");
    let _ = writeln!(out, "            }},");
    let _ = writeln!(out, "            \"hardware\": {{");
    let _ = writeln!(out, "                \"link_port\": false,");
    let _ = writeln!(out, "                \"cartridge_adapter\": -1");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "        }},");
    // The bitstream the core ships. A name the carrier looks for, so it is a constant rather than
    // a fact about the machine — and NOT a place to invent schema: `cores[]` is the field the APF
    // reads, and there is no `core.xlen` in it however much the table knows one.
    let _ = writeln!(out, "        \"cores\": [");
    let _ = writeln!(out, "            {{");
    let _ = writeln!(out, "                \"name\": \"default\",");
    let _ = writeln!(out, "                \"id\": 0,");
    let _ = writeln!(out, "                \"filename\": \"{BITSTREAM}\"");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "        ]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

fn video_json<M: Machine>() -> String {
    match M::VIDEO {
        None => "{\n    \"video\": {\n        \"magic\": \"APF_VER_1\",\n        \"scaler_modes\": []\n    }\n}\n".to_string(),
        Some(v) => format!(
            "{{\n    \"video\": {{\n        \"magic\": \"{APF}\",\n        \
             \"scaler_modes\": [\n            {{\n                \"width\": {},\n                \
             \"height\": {},\n                \"aspect_w\": {},\n                \
             \"aspect_h\": {},\n                \"rotation\": 0,\n                \
             \"mirror\": 0\n            }}\n        ]\n    }}\n}}\n",
            v.width, v.height, v.aspect_w, v.aspect_h
        ),
    }
}

fn info_txt(p: &Carrier) -> String {
    format!("{} - {}\n\n{}\n", p.shortname, p.name, p.description)
}

#[cfg(test)]
mod tests {
    use super::*;
    use soc::{Machine, Pocket};

    fn spade() -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read_to_string(root.join("riscv/src/main.spade")).expect("the video entity")
    }

    /// The number after `pattern` in the generated source, as an integer.
    fn after(text: &str, pattern: &str) -> u16 {
        let rest = &text[text.find(pattern).unwrap_or_else(|| panic!("{pattern}")) + pattern.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().unwrap_or_else(|_| panic!("no number after {pattern}"))
    }

    /// The bug this file exists to stop: `video.json` said 320x240 and the Spade counted
    /// 320x240, and nothing tied the two. Changing one would have left the other lying.
    #[test]
    fn the_carrier_video_is_the_video_the_spade_draws() {
        let Some(v) = <Pocket as Machine>::VIDEO else {
            panic!("crawdad draws a picture");
        };
        let src = spade();
        let (left, right) = (after(&src, "(x >= "), after(&src, "(x < "));
        let (top, bottom) = (after(&src, "(y >= "), after(&src, "(y < "));
        assert_eq!(right - left, v.width, "visible width");
        assert_eq!(bottom - top, v.height, "visible height");
        // And the counters are the frame the scaler mode describes.
        assert_eq!(after(&src, "x == ") + 1, 400);
        assert_eq!(after(&src, "y == ") + 1, 512);
    }
}
