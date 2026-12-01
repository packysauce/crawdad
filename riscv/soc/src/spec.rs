//! The machine, in one place — and in one language.
//!
//! A machine is a *type*, not a value: it implements [`Layout`] with four associated
//! consts and is never instantiated. That is what makes it a compile-time object, and it
//! is the shape a `#[derive(Layout)]` would generate later, so today's `impl` and
//! tomorrow's derive agree.
//!
//! Text cannot be produced in a const context (no `String`, no `format!`), so the three
//! views in [`crate::views`] are a runtime step: `make machine` writes them, `make verify`
//! fails if they are stale. What the compiler can do is refuse to build a machine that
//! cannot exist — see the assertion at the bottom of this file.

#[allow(non_upper_case_globals)]
pub const KiB: u32 = 1024;
#[allow(non_upper_case_globals)]
pub const MiB: u32 = 1024 * 1024;
/// 2 GiB does not fit a `u32` count of bytes at 0x8000_0000, so sizes are `u32` and this is only
/// used where the region starts low enough. See the note on `Hifive`.
#[allow(non_upper_case_globals)] // KiB and MiB are already spelled this way.
pub const GiB: u32 = 1024 * MiB;

// region: scale
/// The address itself, from the ISA crate: an address is a value, and [`Riscv`] is how wide a
/// machine numbers them.
pub use isa::Addr;

/// The shape is an ISA fact, so it lives beside the arithmetic that reads it; this module
/// re-exports it so a board's table names one vocabulary.
pub use isa::{Riscv, Shape};
// endregion: scale

/// The address space a machine with `bits` address bits numbers.
///
/// A 64-bit address space is the whole of `u64`, which is why this saturates instead of
/// shifting past the type: the check is `base + size > space`, and `u64::MAX` is the honest
/// answer for "every address there is".
pub const fn addr_space(bits: u32) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        1u64 << bits
    }
}

/// The pointer width — `Xlen`. Derived from the shape, never declared.
pub const fn xlen<M: Layout>() -> u32 {
    M::Shape::WORD
}

/// Bits in the shift amount, which is however many bits it takes to index a word's bits.
pub const fn shamt_bits<M: Layout>() -> u32 {
    xlen::<M>().trailing_zeros()
}

/// The mask a shift amount is reduced by: `0x1f` on a 32-bit word, `0x3f` on a 64-bit one.
pub const fn shamt_mask<M: Layout>() -> u32 {
    (1u32 << shamt_bits::<M>()) - 1
}

/// Bytes in a word — `Lanes`, the number of addressable byte lanes one word fills.
pub const fn lanes<M: Layout>() -> u32 {
    xlen::<M>() / 8
}

/// The alignment a word access needs, as a count of trailing zero bits — `DataAlign`.
pub const fn data_align<M: Layout>() -> u32 {
    lanes::<M>().trailing_zeros()
}

/// Bytes in an instruction: the one number an encoding declares about itself.
pub const fn fetch<M: Layout>() -> u32 {
    M::INSTR / 8
}

/// The alignment an instruction fetch needs, derived from the instruction width.
pub const fn fetch_align<M: Layout>() -> u32 {
    fetch::<M>().trailing_zeros()
}

/// The highest address in the machine, plus one.
pub const fn space<M: Layout>() -> u64 {
    addr_space(M::Shape::ADDR)
}

/// A machine: everything the layers above need to know about the hardware, as consts.
///
/// Declared: the two types, the instruction width, the bus width, the page, the counter.
/// Derived: everything else, and each derived number is a place where 64 bits lands for free.
/// Every machine's clock domains, as types.
///
/// Each machine's table is built from these, so a name cannot drift from the type that carries it
/// — and two domains are two types even if their rates ever coincide. The same move as
/// `Riscv<WORD, ADDR>`: identity is the type, and the numbers are what you print.
pub mod domains {
    use super::{clock, pin, Clock};

    pub mod crawdad {
        use super::*;
        /// The CPU, the bus and every device on it.
        pub struct Core;
        /// The video generator, and nothing else.
        pub struct Pixel;

        impl Core {
            pub const CLOCK: Clock = clock("core", pin("clk_74a", 74_250_000))
                .doc("The CPU, the bus and every device on it run here.");
        }
        impl Pixel {
            pub const CLOCK: Clock = // Its own pin, not a division of `clk_74a`: the video entity is clocked by the carrier's
            // video bus, and 74.25/12.288 is 6.04 — no integer ratio could produce it. Declaring
            // it as a second `Pin` used to be indistinguishable from a mistake; now the checker
            // reads the rates.
            clock("pixel", pin("clk_video", 12_288_000)).doc(
                "The video generator only. It talks to the CPU through the framebuffer.",
            );
        }
    }

    pub mod hifive {
        use super::*;
        pub struct Core;
        impl Core {
            pub const CLOCK: Clock = clock("core", pin("coreclk", 1_000_000_000))
                .doc("1 GHz from the on-board PLL; one domain for all four harts.");
        }
    }

    pub mod mos {
        use super::*;
        pub struct Core;
        impl Core {
            pub const CLOCK: Clock = clock("core", pin("clk", 1_790_000))
                .doc("1.79 MHz, the 6502's clock.");
        }
    }
}

/// One impl per domain, and the numbers come from the clock the domain declares — so the type and
/// the table are the same fact seen twice, not two facts.
macro_rules! typed_domain {
    ($(($machine:ty, $t:ty, $i:expr)),* $(,)?) => {
        $(
            impl hal::ClockDomain for $t {
                const NAME: &'static str = Self::CLOCK.name;
                // Derived from the table, so a domain and its table entry cannot disagree.
                const HZ: u32 = <$machine as Layout>::CLOCKS[$i].hz(<$machine as Layout>::CLOCKS);
            }
        )*
    };
}

typed_domain!(
    (Crawdad, domains::crawdad::Core, 0),
    (Crawdad, domains::crawdad::Pixel, 1),
    (Hifive, domains::hifive::Core, 0),
    (Mos, domains::mos::Core, 0),
);

pub trait Layout: Sized {
    const NAME: &'static str;
    const DOC: &'static str;

    /// Declared: the word, as a type. `Word<32>` is this machine's.
    type Shape: Shape;
    /// Declared: the address, as a type. It may be a different width from the word — that is
    /// what a machine that is not this one is for.


    /// Declared: bits in an instruction.
    const INSTR: u32 = 32;
    /// Declared: bits the bus moves in one transfer.
    const BUS: u32 = 32;
    /// Declared: bytes in a page. There is no page table yet; the number is still the machine's.
    const PAGE: u32 = 4096;
    /// Declared: bits in the timer's counter.
    const COUNTER: u32 = 64;

    /// Derived: the pointer width.
    const XLEN: u32 = xlen::<Self>();
    /// Derived: bits in a shift amount.
    const SHAMT: u32 = shamt_bits::<Self>();
    /// Derived: the mask a shift amount reduces by.
    const SHAMT_MASK: u32 = shamt_mask::<Self>();
    /// Derived: bytes in a word.
    const LANES: u32 = lanes::<Self>();
    /// Derived: the alignment a word access needs.
    const DATA_ALIGN: u32 = data_align::<Self>();
    /// Derived: bytes in an instruction.
    const FETCH: u32 = fetch::<Self>();
    /// Derived: the alignment an instruction fetch needs.
    const FETCH_ALIGN: u32 = fetch_align::<Self>();
    /// Derived: how many bits an address is in this machine.
    const ADDR_BITS: u32 = Self::Shape::ADDR;
    /// Derived: the highest address plus one.
    const ADDR_SPACE: u64 = space::<Self>();

    /// The units of bus decode, in the order the docs and the decode present them.
    const REGIONS: &'static [Region];
    const IRQS: &'static [Irq];
    /// The picture this machine produces, if it produces one.
    ///
    /// A resolution is a machine fact, not a packaging one: the counters in the Spade and the
    /// scaler mode the platform reports are the same two numbers, and nothing was tying them.
    const VIDEO: Option<Video> = None;

    /// Every clock the machine runs on. A region names one; nothing runs on a clock that is
    /// not here.
    const CLOCKS: &'static [Clock];
}

/// The picture a machine draws: the visible area, and the shape it is presented at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Video {
    pub width: u16,
    pub height: u16,
    pub aspect_w: u8,
    pub aspect_h: u8,
}

pub const fn video(width: u16, height: u16, aspect: (u8, u8)) -> Video {
    Video {
        width,
        height,
        aspect_w: aspect.0,
        aspect_h: aspect.1,
    }
}

/// A clock domain: where the edge comes from, and how fast.
///
/// `hz` is not a field. A rate is a *consequence* of the source — a pin's own rate, or a parent's
/// rate through a ratio — so storing it twice is how a table comes to disagree with itself. Two
/// clocks claiming one pin at two rates becomes a contradiction the checker can see, instead of
/// two lines that look fine.
#[derive(Clone, Copy)]
pub struct Clock {
    pub name: &'static str,
    pub source: Source,
    pub doc: &'static str,
}

/// Where an edge comes from.
#[derive(Clone, Copy)]
pub enum Source {
    /// Straight from a pin, which has a rate: a pin is not a free parameter, and two clocks that
    /// name the same pin have to agree about it.
    Pin { name: &'static str, hz: u32 },
    /// From an earlier clock in the same table: out = in * mult / div.
    ///
    /// The parent is an index rather than a name because a name can dangle or close a cycle, and
    /// an index that must point backwards cannot.
    Pll {
        from: usize,
        mult: u32,
        div: u32,
    },
}

pub const fn clock(name: &'static str, source: Source) -> Clock {
    Clock {
        name,
        source,
        doc: "",
    }
}

/// A source that is a pin at a rate, which is most of them.
pub const fn pin(name: &'static str, hz: u32) -> Source {
    Source::Pin { name, hz }
}

impl Clock {
    /// The rate, derived all the way back to a pin.
    ///
    /// A `Pll` names its parent by index, and the checker requires every parent to come earlier in
    /// the table, so this terminates and a cycle cannot be written down.
    pub const fn hz(&self, clocks: &[Clock]) -> u32 {
        match self.source {
            Source::Pin { hz, .. } => hz,
            Source::Pll { from, mult, div } => clocks[from].hz(clocks) * mult / div,
        }
    }

    pub const fn doc(mut self, doc: &'static str) -> Self {
        self.doc = doc;
        self
    }
}

/// A region is the unit of bus decode: one region, one chip select, one comparison.
/// Sizes are powers of two and bases are aligned to them, so the decode is a pair of
/// comparisons and an offset is a subtraction.
#[derive(Clone, Copy)]
pub struct Region {
    pub name: &'static str,
    pub base: isa::Addr,
    pub size: u32,
    pub kind: Kind,
    pub doc: &'static str,
    pub registers: &'static [Register],
    /// The Spade entity that serves this region on the bus, as a module path
    /// (`console::console`). `None` means the table declares the region but nothing
    /// answers for it yet.
    pub device: Option<&'static str>,
    /// Which clock this region is synchronous to. `None` means the machine's first clock.
    pub clock: Option<&'static str>,
}

impl Region {
    const EMPTY: Region = Region {
        name: "",
        base: isa::Addr(0),
        size: 0,
        kind: Kind::Ram,
        doc: "",
        registers: &[],
        device: None,
        clock: None,
    };

    /// Where the region begins. A literal, so a 56-bit address is written the way a 32-bit one
    /// is and the type decides how wide it is.
    pub const fn at(mut self, base: u64) -> Self {
        self.base = isa::Addr(base);
        self
    }

    pub const fn size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    pub const fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub const fn doc(mut self, doc: &'static str) -> Self {
        self.doc = doc;
        self
    }

    pub const fn registers(mut self, registers: &'static [Register]) -> Self {
        self.registers = registers;
        self
    }

    /// Name the Spade entity that answers for this region.
    pub const fn device(mut self, device: &'static str) -> Self {
        self.device = Some(device);
        self
    }

    /// Put this region in a clock domain other than the machine's first.
    pub const fn clock(mut self, clock: &'static str) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Last address inside the region.
    pub const fn end(&self) -> isa::Addr {
        // `base + size` may be exactly the top of the address space, so subtract first.
        isa::Addr(self.base.get() + (self.size as u64 - 1))
    }
}

pub const fn region(name: &'static str) -> Region {
    Region {
        name,
        ..Region::EMPTY
    }
}

#[derive(Clone, Copy)]
pub struct Register {
    pub name: &'static str,
    /// Byte offset from the region's base.
    pub offset: u32,
    /// Bits.
    pub width: u16,
    pub access: Access,
    pub doc: &'static str,
}

impl Register {
    const EMPTY: Register = Register {
        name: "",
        offset: 0,
        width: 32,
        access: Access::Rw,
        doc: "",
    };

    pub const fn at(mut self, offset: u32) -> Self {
        self.offset = offset;
        self
    }

    pub const fn width(mut self, width: u16) -> Self {
        self.width = width;
        self
    }

    pub const fn access(mut self, access: Access) -> Self {
        self.access = access;
        self
    }

    pub const fn doc(mut self, doc: &'static str) -> Self {
        self.doc = doc;
        self
    }
}

pub const fn register(name: &'static str) -> Register {
    Register {
        name,
        ..Register::EMPTY
    }
}

/// An interrupt source. M-mode only, so there is no external controller yet: a source is
/// just a code the kernel sees in `mcause` with the interrupt bit set.
#[derive(Clone, Copy)]
pub struct Irq {
    pub name: &'static str,
    pub code: u32,
    pub doc: &'static str,
}

impl Irq {
    const EMPTY: Irq = Irq {
        name: "",
        code: 0,
        doc: "",
    };

    pub const fn code(mut self, code: u32) -> Self {
        self.code = code;
        self
    }

    pub const fn doc(mut self, doc: &'static str) -> Self {
        self.doc = doc;
        self
    }
}

pub const fn irq(name: &'static str) -> Irq {
    Irq { name, ..Irq::EMPTY }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ram,
    Mmio,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Ram => "ram",
            Kind::Mmio => "mmio",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Rw,
    // Every register in the table is `rw` today; these exist so the next device can say
    // what it is instead of leaving a comment.
    #[allow(dead_code)]
    Ro,
    #[allow(dead_code)]
    Wo,
}

impl Access {
    pub fn as_str(self) -> &'static str {
        match self {
            Access::Rw => "rw",
            Access::Ro => "ro",
            Access::Wo => "wo",
        }
    }
}

/// The machine this repository builds.
pub struct Crawdad;

impl Layout for Crawdad {
    const NAME: &'static str = "crawdad";

    type Shape = Riscv<32>;

    const DOC: &'static str =
        "A 32-bit RISC-V machine on a Cyclone V. One address space, a handful of devices, \
         no memory management: the kernel is trusted and so is everything it runs.";

    const REGIONS: &'static [Region] = &[
        region("bram")
            .at(0x0000_0000)
            .size(16 * KiB)
            .kind(Kind::Ram)
            .doc("16 KiB of block RAM. Reset vector, stacks, and the first programs.")
            .device("bram::bram"),
        region("console")
            .at(0x8000_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc(
                "Write a byte, the testbench prints it. The only output device until the \
                 framebuffer console exists.",
            )
            .device("console::console"),
        region("timer")
            .at(0x8004_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc("CLINT-shaped 64-bit counter and compare register.")
            .registers(&[
                register("mtime")
                    .at(0x0)
                    .width(Self::COUNTER as u16)
                    .access(Access::Rw)
                    .doc("Free-running counter, incremented every clock."),
                register("mtimecmp")
                    .at(0x8)
                    .width(Self::COUNTER as u16)
                    .access(Access::Rw)
                    .doc("The timer interrupts when mtime >= mtimecmp."),
            ])
            .device("timer::timer"),
        region("exit")
            .at(0x8000_1000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc(
                "Write a byte and the machine halts with it as its exit code. How a testbench \
                 learns that a program finished, and whether it liked the answer.",
            )
            .device("exit::exit"),
        region("mailbox")
            .at(0x8008_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc(
                "Sixteen shared 32-bit words. The first thing two cores will need from each other.",
            )
            .device("mailbox::mailbox"),
        region("sdram")
            .at(0x9000_0000)
            .size(64 * MiB)
            .kind(Kind::Ram)
            .doc(
                "64 MiB behind the SDRAM controller: 4 banks x 8192 rows x 1024 columns x 16 bit.",
            ),
    ];

    const IRQS: &'static [Irq] = &[irq("timer")
        .code(7)
        .doc("Layout timer interrupt; mcause reads 0x8000_0007.")];

    const CLOCKS: &'static [Clock] = &[
        domains::crawdad::Core::CLOCK,
        domains::crawdad::Pixel::CLOCK,
    ];

    const VIDEO: Option<Video> = Some(video(320, 240, (4, 3)));
}

// A machine that cannot exist does not compile. The const evaluator cannot format, so the
// build reports only this message — `cargo test --lib` runs with this assertion
// switched off and names the offending region instead.
#[cfg(not(test))]
const _: () = assert!(
    crate::validate::check::<Crawdad>().is_ok(),
    "riscv/soc/src/spec.rs: the machine table is invalid (cargo test --lib says why)"
);

/// One field of the device bus interface. The Spade view emits `DeviceOut` from this list and
/// the progress page draws its bit layout, so the two cannot disagree about what is on the wire.
pub struct Field {
    pub name: &'static str,
    pub repr: Repr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repr {
    Bool,
    Word,
    Byte,
}

impl Repr {
    /// Bits in the packed struct. `Option<T>` is a tag plus a payload, and a word is
    /// whatever the bus is declared to be.
    pub const fn bits(self, bus: u32) -> u32 {
        match self {
            Repr::Bool => 1,
            Repr::Word => bus,
            Repr::Byte => 9,
        }
    }

    /// How the field is spelled in Spade. A word is whatever the machine's word is, asked for
    /// rather than assumed.
    pub fn spade<'a>(self, word: &'a str) -> &'a str {
        match self {
            Repr::Bool => "bool",
            Repr::Word => word,
            Repr::Byte => "Option<uint<8>>",
        }
    }

    pub const fn note(self) -> &'static str {
        match self {
            Repr::Bool => "a single wire",
            Repr::Word => "whatever you asked for",
            Repr::Byte => "a flag bit and 8 data bits",
        }
    }
}

pub const fn field(name: &'static str, repr: Repr) -> Field {
    Field { name, repr }
}

/// What every device returns to the bus. Order is the packing order, most significant first.
pub const DEVICE_OUT: &[Field] = &[
    field("ready", Repr::Bool),
    field("rdata", Repr::Word),
    field("irq", Repr::Bool),
    field("tx", Repr::Byte),
    field("halt", Repr::Byte),
];

/// Total width of the packed `DeviceOut`.
pub const fn bus_bits(bus: u32) -> u32 {
    let mut i = 0;
    let mut sum = 0;
    while i < DEVICE_OUT.len() {
        sum += DEVICE_OUT[i].repr.bits(bus);
        i += 1;
    }
    sum
}

/// A second platform, for the day the same description has to describe different silicon.
///
/// The SiFive HiFive Unleashed (FU540): four RV64GC cores, 2 GiB of DDR, a UART and a PLIC at
/// the addresses the ISA ecosystem expects. Nothing here is generated for it yet — the machine
/// is not the one this repository builds — but it is a `Layout`, so every view already renders
/// it, and the places where it does not fit are the places where the abstraction is not yet
/// general enough.
///
/// What it forces, and what is not done:
/// - **addresses wider than 32 bits.** `Region::base` is a `u32`, which covers 0x8000_0000 but
///   not a 56-bit physical address. `u64` is the fix, and it is a one-line change everywhere
///   that assumes a word.
/// - **RV64.** `riscv/isa` is RV32I only. A second platform needs the ISA to be a parameter
///   alongside the machine, which is the point of the table being data.
/// - **real devices.** The UART here has a register map from the manual, not from our RTL:
///   the first evidence that the device shape generalises past what we wrote ourselves.
pub struct Hifive;

impl Layout for Hifive {
    const NAME: &'static str = "hifive";

    // The two widths a HiFive has and this machine does not: a 64-bit word and a 56-bit
    // physical address. Both are a type parameter, and the derived numbers follow.
    type Shape = Riscv<64, 56>;

    const DOC: &'static str =
        "A SiFive HiFive Unleashed: four RV64GC cores, 2 GiB of DDR, and the devices the \
         ecosystem expects. A second platform, kept in the table so the abstraction is tested \
         by something other than the machine it was written for.";

    const REGIONS: &'static [Region] = &[
        region("clint")
            .at(0x0200_0000)
            .size(64 * KiB)
            .kind(Kind::Mmio)
            .doc("Core local interrupts: mtime and mtimecmp per hart.")
            .registers(&[
                register("mtimecmp0")
                    .at(0x4000)
                    .width(64)
                    .access(Access::Rw)
                    .doc("Timer compare for hart 0; the same shape as our own timer device."),
                register("msip0")
                    .at(0x0000)
                    .width(32)
                    .access(Access::Rw)
                    .doc("Software interrupt, written to poke another hart."),
            ]),
        region("uart0")
            .at(0x1001_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc("The first console: an NS16550A, one byte at offset 0.")
            .registers(&[
                register("thr")
                    .at(0x0)
                    .width(8)
                    .access(Access::Wo)
                    .doc("Transmit holding register."),
                register("lsr")
                    .at(0x5)
                    .width(8)
                    .access(Access::Ro)
                    .doc("Line status; bit 5 says the fifo is empty."),
            ]),
        region("plic")
            .at(0x0c00_0000)
            .size(4 * MiB)
            .kind(Kind::Mmio)
            .doc("Platform-level interrupt controller: 53 sources, one enable bit each.")
            .registers(&[
                register("priority1")
                    .at(0x4)
                    .width(32)
                    .access(Access::Rw)
                    .doc("Priority of source 1 (uart0)."),
                register("enable")
                    .at(0x2000)
                    .width(32)
                    .access(Access::Rw)
                    .doc("Enable bits for hart 0, context 0."),
            ]),
        region("ddr")
            .at(0x8000_0000)
            .size(2 * GiB)
            .kind(Kind::Ram)
            .doc("2 GiB of DDR3: the reset vector, the kernel, and everything else."),
    ];

    const IRQS: &'static [Irq] = &[
        irq("uart0")
            .code(10)
            .doc("UART0 interrupt, through the PLIC."),
        irq("clint")
            .code(7)
            .doc("Machine timer, the same cause code our own machine uses."),
    ];

    const CLOCKS: &'static [Clock] = &[domains::hifive::Core::CLOCK];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A width is a parameter, not a literal: the same code answers for any width.
    #[test]
    fn a_width_carries_its_bits() {
        assert_eq!(<Riscv<32> as Shape>::WORD, 32);
        assert_eq!(<Riscv<32> as Shape>::ADDR, 32, "the address defaults to the word");
        assert_eq!(<Riscv<64, 56> as Shape>::WORD, 64);
        assert_eq!(<Riscv<64, 56> as Shape>::ADDR, 56, "a narrower pointer");
    }

    /// A word and an address are the same width here, and are still different things.
    ///
    /// The widths used to be two marker types, so the distinction could be drawn between them.
    /// One shape means the numbers are two fields of one type — so the distinction is drawn where
    /// it belongs: between the values. If `Addr` ever became an alias of the word, this stops
    /// compiling.
    #[test]
    fn a_word_is_not_an_address() {
        assert_eq!(<Riscv<32> as Shape>::WORD, <Riscv<32> as Shape>::ADDR);
        fn takes_word(_: isa::Word) {}
        takes_word(0);
        fn takes_addr(_: Addr) {}
        takes_addr(Addr(0));
    }

    /// A machine whose word and address are not this one's, to prove the derived numbers are
    /// derived rather than typed.
    struct Wide;

    impl Layout for Wide {
        const NAME: &'static str = "wide";
        const DOC: &'static str = "";

        type Shape = Riscv<64, 56>;

        const REGIONS: &'static [Region] = &[];
        const IRQS: &'static [Irq] = &[];
        const CLOCKS: &'static [Clock] = &[];
    }

    #[test]
    fn the_derived_numbers_follow_the_types() {
        assert_eq!(Crawdad::XLEN, 32);
        assert_eq!(Crawdad::SHAMT, 5);
        assert_eq!(Crawdad::SHAMT_MASK, 0x1f);
        assert_eq!(Crawdad::LANES, 4);
        assert_eq!(Crawdad::DATA_ALIGN, 2);
        assert_eq!(Crawdad::FETCH, 4);
        assert_eq!(Crawdad::FETCH_ALIGN, 2);
        assert_eq!(Crawdad::ADDR_SPACE, 1 << 32);
    }

    #[test]
    fn a_wide_machine_gets_the_wide_answers() {
        assert_eq!(Wide::XLEN, 64);
        assert_eq!(Wide::SHAMT, 6);
        assert_eq!(Wide::SHAMT_MASK, 0x3f);
        assert_eq!(Wide::LANES, 8);
        assert_eq!(Wide::DATA_ALIGN, 3);
        assert_eq!(Wide::ADDR_SPACE, 1 << 56);
    }

    /// The second machine's table is described at its own width: every region fits the 56-bit
    /// space, which is the thing the 32-bit address space could not have said.
    #[test]
    fn the_second_machine_has_a_wide_address_space() {
        assert!(Hifive::ADDR_SPACE > Crawdad::ADDR_SPACE);
        for r in Hifive::REGIONS {
            assert!(
                r.base.get() + r.size as u64 <= Hifive::ADDR_SPACE,
                "{} escapes the address space",
                r.name
            );
        }
    }

    /// The scale is not RV32-shaped: an eight-bit word and a sixteen-bit address answer for
    /// themselves, and the numbers that follow from the two types follow.
    #[test]
    fn a_machine_that_is_not_this_one_compiles() {
        assert_eq!(Mos::XLEN, 8);
        assert_eq!(Mos::SHAMT, 3);
        assert_eq!(Mos::SHAMT_MASK, 0x7);
        assert_eq!(Mos::LANES, 1);
        assert_eq!(Mos::DATA_ALIGN, 0);
        assert_eq!(Mos::FETCH, 1);
        assert_eq!(Mos::ADDR_SPACE, 1 << 16);
        assert_ne!(Mos::XLEN, Mos::ADDR_SPACE.trailing_zeros());
        crate::validate::check::<Mos>().expect("the second machine is a valid table");
    }

    /// An address is a value, not a word: a region may begin above 4 GiB, which is the thing a
    /// `u32` base could not have described.
    #[test]
    fn an_address_is_not_a_word() {
        let above = region("ddr").at(0x1_0000_0000).size(0x1000);
        assert!(above.base.get() > u32::MAX as u64, "the base is wider than a word");
        assert_eq!(above.base.get(), 1 << 32);
        assert_eq!(above.end().get(), (1 << 32) + 0xfff);
    }

    #[test]
    fn the_bus_is_the_machines_bus() {
        assert_eq!(bus_bits(32), bus_bits(Crawdad::BUS));
        assert_eq!(bus_bits(64), bus_bits(32) + 32);
    }
}

// region: a-machine-that-is-not-this-one
/// A machine whose word and address disagree, and neither is this one's.
///
/// The shape a 6502 has: an eight-bit word, a sixteen-bit address, an opcode one byte wide.
/// There are no instruction rows and no devices — its only job is to be *built*, because a
/// table that can describe only RV32 is a table that has hidden the conflations the rest of
/// this repository was written to remove.
///
/// It is a `Layout`, so every view renders it, and the numbers it derives are the evidence:
/// `XLEN` 8, `LANES` 1, `SHAMT` 3, `ADDR_SPACE` 64 KiB.
pub struct Mos;

impl Layout for Mos {
    const NAME: &'static str = "mos";

    const DOC: &'static str =
        "A 6502-shaped machine: an eight-bit word, a sixteen-bit address, and an opcode one \
         byte wide. Not our silicon; the scale is the point.";

    type Shape = Riscv<8, 16>;

    /// The opcode is one byte, so a fetch is one byte and the fetch alignment is trivial.
    const INSTR: u32 = 8;
    /// One byte per transfer: this machine has no bus wider than its word.
    const BUS: u32 = 8;
    /// A 6502 page is 256 bytes, which is what the stack and the zero page are indexed by.
    const PAGE: u32 = 256;
    /// There is no counter in this description; the number is still the machine's to state.
    const COUNTER: u32 = 0;

    const REGIONS: &'static [Region] = &[
        region("ram")
            .at(0x0000)
            .size(2 * KiB)
            .kind(Kind::Ram)
            .doc("Two kilobytes of RAM: the zero page, the stack, and whatever is left."),
        region("rom")
            .at(0xe000)
            .size(8 * KiB)
            .kind(Kind::Ram)
            .doc("Eight kilobytes of ROM at the top of the address space: the reset vector."),
    ];

    const IRQS: &'static [Irq] = &[];

    const CLOCKS: &'static [Clock] = &[domains::mos::Core::CLOCK];
}
// endregion: a-machine-that-is-not-this-one
