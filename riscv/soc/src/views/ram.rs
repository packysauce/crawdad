//! The RAM windows, generated because their depth and their contents are data.
//!
//! A `Memory` is declared by the entity that holds it, so each window the table gives a RAM device
//! is its own entity here: the program memory is preloaded with the image, the text layer starts
//! blank, and the video's read side will need somewhere to live that is not the program's.
//!
//! Spade wants memory initial values as literals at the instantiation site (there is no `const`,
//! and a function call is not known at compile time), so a RAM whose contents come from Rust is
//! a RAM the generator writes.

use std::fmt::Write as _;

use soc::{Board, Machine, WORDS};

/// The machine's program memory: the block RAM the image is loaded into.
pub fn bram<M: Board>() -> String {
    let lanes = window_lanes::<M>("memory");
    assert_registered("memory", window_latency::<M>("memory"));
    // A 32-bit port with byte granularity is four byte-wide memories. That split, and the one
    // cycle the read costs, are the port's facts — the second of which the table had wrong until
    // this assertion existed to check it.
    let memory_word = if lanes == 1 { "memory" } else { "memories" };
    let about = [
        format!("{} KiB of block RAM as the bus sees it: {WORDS} words with byte enables,", WORDS * 4 / 1024),
        format!("preloaded with the program: {}.", soc::image::source()),
        String::new(),
        format!("{lanes} byte-wide {memory_word}, not one word-wide one, because a byte store"),
        "must not read-modify-write: each byte lane has its own write enable straight from the"
            .to_string(),
        "strobe. The read is registered inside the lane, which is the shape M10K infers; the"
            .to_string(),
        "acknowledge is registered beside it so data and `ready` still arrive together."
            .to_string(),
    ];
    let image = crate::image::bytes(lanes);
    let stride = lanes.max(4);
    memory::<M>(
        "bram",
        &about,
        |word, lane| image[word * stride + lane],
        WORDS,
        lanes,
    )
}

/// Writable kernel RAM, initialized from the data portion of the linked image.
pub fn dataram<M: Board>() -> String {
    let Some(region) = M::REGIONS.iter().find(|r| r.capability.key == "dataram") else {
        return "// This machine declares no kernel data RAM.\n".to_string();
    };
    let lanes = window_lanes::<M>("dataram");
    assert_registered("dataram", window_latency::<M>("dataram"));
    let words = (region.size / 4) as usize;
    let image = crate::image::bytes(lanes);
    let stride = lanes.max(4);
    let first = region.base.word() as usize / 4;
    memory::<M>(
        "dataram",
        &["Writable kernel data and stack; initial data comes from the kernel image.".to_string()],
        |word, lane| image[(first + word) * stride + lane],
        words,
        lanes,
    )
}

/// The text layer: the top 320x120 of the picture, one bit per pixel, starting blank.
///
/// Its own memory rather than a window into the program's: the two are the same size and would
/// share nothing but a name if one entity were instantiated twice, and the video will want a read
/// side that the program's RAM must not have.
pub fn framebuffer<M: Board>() -> String {
    let words = match window_words::<M>("framebuffer") {
        Some(words) => words,
        // A sketch machine has no picture to put text on, so it gets no module — and the machine
        // page already draws the dashed card that says so.
        None => {
            return "// Generated from riscv/soc/src/machine.rs by the `machine` crate — do not edit.\n\
                    //\n\
                    // This machine declares no text layer.\n"
                .to_string()
        }
    };
    let about = [
        format!("{} KiB of block RAM as the bus sees it: {words} words with byte enables,", words * 4 / 1024),
        "starting blank: the text layer is the kernel's to draw.".to_string(),
        String::new(),
        "One bit per pixel, 40 bytes a row: 320x120, the top half of the 320x240 picture. The"
            .to_string(),
        "kernel draws glyphs here and the video entity will read them; the bottom half of the"
            .to_string(),
        "picture stays the video's own gradient.".to_string(),
    ];
    memory::<M>(
        "framebuffer",
        &about,
        |_, _| 0,
        words,
        window_lanes::<M>("framebuffer"),
    )
}

/// Words in the window the table calls `key`, as the bus will see it.
fn window_words<M: Board>(key: &str) -> Option<usize> {
    let region = M::REGIONS
        .iter()
        .find(|region| region.capability.key == key)?;
    Some((region.size / 4) as usize)
}

/// Bytes in a transfer the region's write port asks for: a 32-bit port with 8-bit granularity is
/// four lanes, which is why a byte store is not a read-modify-write. Falls back to the word width
/// for a region that declares no accessor, which is the bus's own width.
/// The latency the table declares for a RAM window's accessor.
///
/// This generator emits a **registered** read — an M10K needs one — so the table has to say one
/// cycle. It said zero for every region until 2026-12-08, and nothing read the field, which is how
/// the table and the RTL came to disagree about when data arrives. [`assert_registered`] is the
/// join: a machine whose table says otherwise fails to generate rather than booting a cycle off.
fn window_latency<M: Board>(key: &str) -> Option<u32> {
    M::REGIONS
        .iter()
        .find(|region| region.capability.key == key)
        .and_then(|region| region.ports.first())
        .map(|port| port.latency)
}

fn assert_registered(key: &str, latency: Option<u32>) {
    if let Some(latency) = latency {
        assert!(
            latency == 1,
            "views/ram.rs emits a registered read, so the `{key}` port must declare latency 1, \
             not {latency}: the table would say data arrives before it does"
        );
    }
}

fn window_lanes<M: Board>(key: &str) -> usize {
    let region = M::REGIONS
        .iter()
        .find(|region| region.capability.key == key);
    let port = region.and_then(|region| region.ports.iter().find(|port| port.access.writes()));
    match port {
        Some(port) => (port.width / port.granularity) as usize,
        None => M::LANES as usize,
    }
}

/// One `DeviceOut`-shaped memory: byte enables, a registered read and one acknowledge per
/// request. `contents(w, lane)` is byte `lane` of word `w`.
fn memory<M: Machine>(
    entity: &str,
    about: &[String],
    contents: impl Fn(usize, usize) -> u8,
    words: usize,
    lanes: usize,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/soc/src/machine.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    for line in about {
        if line.is_empty() {
            let _ = writeln!(out, "//");
        } else {
            let _ = writeln!(out, "// {line}");
        }
    }

    let _ = writeln!(
        out,
        "\nuse std::mem::clocked_memory_init;\nuse std::mem::read_memory;\n\nuse super::DeviceOut;"
    );

    let _ = writeln!(out, "\n#[no_mangle]");
    let _ = writeln!(out, "pub entity {entity}(");
    for port in ["clk: clock,", "rst: bool,", "valid: bool,", "write: bool,"] {
        let _ = writeln!(out, "    {port}");
    }
    let _ = writeln!(out, "    addr: {},", crate::views::addr::<M>());
    let _ = writeln!(out, "    wdata: {},", crate::views::word::<M>());
    let _ = writeln!(out, "    strb: uint<{lanes}>,");
    let _ = writeln!(out, ") -> DeviceOut {{");
    let _ = writeln!(
        out,
        "    let word: uint<{}> = trunc(addr >> {});",
        words.trailing_zeros(),
        M::DATA_ALIGN
    );
    for lane in 0..lanes {
        let _ = writeln!(out, "\n    let s{lane}: uint<1> = trunc(strb >> {lane});");
        let _ = writeln!(
            out,
            "    let b{lane}: uint<8> = trunc(wdata >> {});",
            lane * 8
        );
    }

    for lane in 0..lanes {
        let _ = writeln!(
            out,
            "    let lane{lane}: Memory<uint<8>, {words}> = inst clocked_memory_init("
        );
        let _ = writeln!(out, "        clk,");
        // `valid` is this window's own decode ANDed with the request, so it is what keeps a store
        // to another device from writing here too. Without it every byte the console took also
        // landed in the program at `addr >> 2` truncated to the memory's width.
        let _ = writeln!(
            out,
            "        [(valid && write && (s{lane} == 1), word, b{lane})],"
        );
        let _ = write!(out, "        [");
        for w in 0..words {
            if w > 0 {
                out.push_str(", ");
            }
            let _ = write!(out, "{}", contents(w, lane));
        }
        let _ = writeln!(out, "],");
        let _ = writeln!(out, "    );");
    }

    // Registered read, and no reset on it. Both halves are the inference: a block RAM needs a
    // register on its read to become M10K, and Quartus refuses to infer one whose read register
    // has a reset at all, because a RAM's output register cannot. The core holds `valid` until it
    // sees `ready`, so the extra cycle costs latency, not correctness.
    for lane in 0..lanes {
        let _ = writeln!(
            out,
            "\n    reg(clk) r{lane}: uint<8> = inst read_memory(lane{lane}, word);"
        );
    }
    let _ = writeln!(
        out,
        "    // One acknowledge per request, a cycle after it arrives: the same cycle the data does."
    );
    let _ = writeln!(out, "    reg(clk) answered: bool reset(rst: false) = valid;");
    let _ = writeln!(out, "\n    DeviceOut {{");
    let _ = writeln!(out, "        ready: answered,");
    let _ = writeln!(
        out,
        // Gated by `answered`: the read registers hold the *last* address read, not this one, and
        // a reply that is always driven would mix this window's stale word into another device's
        // answer once the bus stops muxing and starts OR-ing — which it must, because the console
        // answers in the same cycle and this device answers a cycle later.
        "        rdata: if answered {{ zext(r0) | (zext(r1) << 8) | (zext(r2) << 16) | (zext(r3) << 24) }} else {{ 0 }},"
    );
    let _ = writeln!(out, "        irq: false,");
    let _ = writeln!(out, "        tx: None,");
    let _ = writeln!(out, "        halt: None,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}
