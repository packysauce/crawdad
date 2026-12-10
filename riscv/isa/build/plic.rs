//! The controller's memory map, read out of the controller's specification.
//!
//! `riscv/riscv-plic-spec` is a separate document from the ISA manual, in AsciiDoc, and it is where
//! `hal::plic`'s five numbers came from by hand: three block base addresses and two strides. Every
//! one of them is a sentence in it —
//!
//! ```text
//! The base address of Interrupt Source Priority block within PLIC Memory Map region is fixed at 0x000000.
//! The base address of Interrupt Pending Bits block within PLIC Memory Map region is fixed at 0x001000.
//! The base address of Interrupt Enable Bits block within PLIC Memory Map region is fixed at 0x002000.
//! The base address of Priority Thresholds register block is located at 4K alignment starts
//!     from offset 0x200000.
//! ```
//!
//! — and the two strides are arithmetic over its own memory map, which lists the same register for
//! context 0, context 1 and context 15871:
//!
//! ```text
//! 0x002000: Interrupt Source #0 to #31 Enable Bits on context 0
//! 0x002080: Interrupt Source #0 to #31 Enable Bits on context 1      → 0x80 between contexts
//! base + 0x200000: Priority threshold for context 0
//! base + 0x201000: Priority threshold for context 1                  → 0x1000 between contexts
//! ```
//!
//! So the map is *derived*, not transcribed: the sentences give the four offsets, and the difference
//! between context 0 and context 1 gives each stride.

/// What the controller's map comes to.
#[derive(Debug, PartialEq, Eq)]
pub struct Map {
    /// Where the per-source priority words start.
    pub priority: u32,
    /// Where the pending bits start.
    pub pending: u32,
    /// Where context 0's enable bits start.
    pub enable: u32,
    /// The bytes between one context's enable block and the next.
    pub enable_stride: u32,
    /// Where context 0's threshold and claim/complete pair starts.
    pub context: u32,
    /// The bytes between one context's pair and the next.
    pub context_stride: u32,
    /// How many sources the specification's map describes.
    pub sources: u32,
}

/// Read the map out of `riscv-plic.adoc`. `None` if a fact this depends on has moved.
pub fn read(text: &str) -> Option<Map> {
    let offset_after = |needle: &str| -> Option<u32> {
        let at = text.find(needle)?;
        let rest = &text[at + needle.len()..];
        let hex = rest.split_once("0x")?.1;
        let digits: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        u32::from_str_radix(&digits, 16).ok()
    };

    // The three blocks, each named in a sentence. The enable sentence wraps a line in the source,
    // so both spellings are tried.
    let priority = offset_after("Priority block within PLIC Memory Map region is fixed at ")?;
    let pending = offset_after("Pending Bits block within PLIC Memory Map region is fixed at ")?;
    let enable = offset_after("Enable Bits block within PLIC Memory Map region is\nfixed at ")
        .or_else(|| offset_after("Enable Bits block within PLIC Memory Map region is fixed at "))?;
    // "…is located at 4K alignment starts\nfrom offset 0x200000."
    let context = offset_after("from offset ")?;

    // The strides, from the list of every context's copy of the same register: `0x002000` is
    // context 0's enable bits and `0x002080` is context 1's, so the stride is the gap. Same for the
    // threshold/claim pair at `base + 0x200000` and `base + 0x201000`.
    let mut enable_gap = None;
    let mut context_gap = None;
    let mut enable_context0 = None;
    let mut context_context0 = None;
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("base + ").unwrap_or(line);
        let Some((offset, rest)) = line.split_once(':') else {
            continue;
        };
        let Ok(offset) = u32::from_str_radix(offset.trim().trim_start_matches("0x"), 16) else {
            continue;
        };
        // The listing writes the first word of each context's enable block two ways — "Enable bits
        // for sources 0-31 on context 0" in the overview and "Interrupt Source #0 to #31 Enable Bits
        // on context 0" in the block's own map — so the match is on the words that survive both and
        // on the source range that says this is the *first* word, not the fifth.
        let enable_start = rest.to_lowercase().contains("enable bit")
            && (rest.contains("sources 0-31") || rest.contains("#0 to #31"));
        if enable_start {
            if rest.ends_with("on context 0") && enable_context0.is_none() {
                enable_context0 = Some(offset);
            } else if rest.ends_with("on context 1") {
                enable_gap = enable_context0.map(|zero| offset - zero).or(enable_gap);
            }
        }
        // `ends_with`, not `contains`: the map also lists context **15871**, and a `contains` there
        // reads that context's offset as if it were context 1's — which it did, once, and produced a
        // stride of 0x1dff000. First match wins for the same reason.
        if rest.ends_with("Priority threshold for context 1") && context_gap.is_none() {
            context_gap = context_context0.map(|zero| offset - zero);
        }
        if rest.ends_with("Priority threshold for context 0") && context_context0.is_none() {
            context_context0 = Some(offset);
        }
    }
    let enable_stride = enable_gap?;
    let context_stride = context_gap?;

    // "Interrupt Source #0 to #1023" — the map's own last source, plus one. The first occurrence
    // of that phrase in the document is the *table cell* `#0 to #N`, so this takes the largest
    // number the phrase is followed by rather than the first: a cell that says `N` is not a fact
    // and must not be read as one.
    let sources = {
        let mut highest: Option<u32> = None;
        let mut from = 0usize;
        while let Some(at) = text[from..].find("Interrupt Source #0 to #") {
            let start = from + at + "Interrupt Source #0 to #".len();
            let rest = &text[start..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(last) = digits.parse::<u32>() {
                highest = Some(highest.map_or(last, |seen: u32| seen.max(last)));
            }
            from = start;
        }
        highest? + 1
    };

    Some(Map {
        priority,
        pending,
        enable,
        enable_stride,
        context,
        context_stride,
        sources,
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The real document: three block offsets taken from the sentences that name them, and the two
    /// strides as the gap between context 0's copy of a register and context 1's.
    ///
    /// The map also lists context **15871**, whose threshold is at `0x3FFF000`. A reader that matched
    /// `context 1` with `contains` instead of `ends_with` reads that line as context 1's and comes
    /// back with a stride of `0x1FFF000` — which is what this once did, and what this catches.
    #[test]
    fn the_controllers_map_gives_the_numbers_the_driver_uses() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("spec/plic/riscv-plic.adoc");
        let Ok(text) = std::fs::read_to_string(path) else {
            return; // not fetched; the crate tests do not require the download
        };
        let map = read(&text).expect("the memory map is not where this reader looks");
        assert_eq!(
            (map.priority, map.pending, map.enable, map.context),
            (0x000000, 0x001000, 0x002000, 0x200000)
        );
        assert_eq!((map.enable_stride, map.context_stride), (0x80, 0x1000));
        assert_eq!(map.sources, 1024);
    }

    /// The block's own map spells the enable words differently from the overview ("Interrupt Source
    /// #0 to #31 Enable Bits" rather than "Enable bits for sources 0-31"), and either listing alone
    /// has to be enough: they are two views of one map, and the document is free to drop one.
    #[test]
    fn either_spelling_of_the_enable_listing_gives_the_stride() {
        let own = "\
	0x002000: Interrupt Source #0 to #31 Enable Bits on context 0
	0x002080: Interrupt Source #0 to #31 Enable Bits on context 1
";
        let overview = "\
	base + 0x002000: Enable bits for sources 0-31 on context 0
	base + 0x002080: Enable bits for sources 0-31 on context 1
";
        for listing in [own, overview] {
            let text = format!(
                "The base address of Interrupt Source Priority block within PLIC Memory Map region \
                 is fixed at 0x000000.\n\
                 The base address of Interrupt Pending Bits block within PLIC Memory Map region is \
                 fixed at 0x001000.\n\
                 The base address of Interrupt Enable Bits block within PLIC Memory Map region is\n\
                 fixed at 0x002000.\n\
                 from offset 0x200000.\n\
                 {listing}\
                 \tbase + 0x200000: Priority threshold for context 0\n\
                 \tbase + 0x201000: Priority threshold for context 1\n\
                 |Interrupt Enable Bit of Interrupt Source #0 to #1023\n"
            );
            let map = read(&text).expect("the synthetic map is not where this reader looks");
            assert_eq!(map.enable_stride, 0x80, "{listing}");
            assert_eq!(map.context_stride, 0x1000, "{listing}");
            assert_eq!(map.sources, 1024, "{listing}");
        }
    }
}
