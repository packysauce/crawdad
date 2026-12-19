//! The machine, in one place — and in one language.
//!
//! A machine is a *type*, not a value, and it is never instantiated. That is what makes it a
//! compile-time object, and it is the shape a `#[derive(...)]` would generate later, so today's
//! `impl` and tomorrow's derive agree.
//!
//! The two traits are the two kinds of fact: [`Machine`] is the **design** — what is cast, the
//! word and the address, the instruction, the bus, the page, the counter, and the numbers that
//! follow from them — and [`Board`] is the **placement** — the name, the table, and where the
//! regions, interrupts and clocks landed. A view that only needs the word width says [`Machine`];
//! one that reads the table says [`Board`].
//!
//! Text cannot be produced in a const context (no `String`, no `format!`), so the three
//! views in [`crate::views`] are a runtime step: `make machine` writes them, `make verify`
//! fails if they are stale. What the compiler can do is refuse to build a machine that
//! cannot exist — see the assertion at the bottom of this file.

use crate::{cap, device};

pub use hal::protection::Rights;

#[allow(non_upper_case_globals)]
pub const KiB: u32 = 1024;
#[allow(non_upper_case_globals)]
pub const MiB: u32 = 1024 * 1024;
/// 2 GiB does not fit a `u32` count of bytes at 0x8000_0000, so sizes are `u32` and this is only
/// used where the region starts low enough. See the note on `Hifive`.
#[allow(non_upper_case_globals)] // KiB and MiB are already spelled this way.
pub const GiB: u32 = 1024 * MiB;

/// Minimum space the kernel linker leaves above static data for its stack.
pub const KERNEL_STACK_RESERVE: u32 = 2 * KiB;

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
pub const fn xlen<M: Machine>() -> u32 {
    M::Shape::WORD
}

/// Bits in the shift amount, which is however many bits it takes to index a word's bits.
pub const fn shamt_bits<M: Machine>() -> u32 {
    xlen::<M>().trailing_zeros()
}

/// The mask a shift amount is reduced by: `0x1f` on a 32-bit word, `0x3f` on a 64-bit one.
pub const fn shamt_mask<M: Machine>() -> u32 {
    (1u32 << shamt_bits::<M>()) - 1
}

/// Bytes in a word — `Lanes`, the number of addressable byte lanes one word fills.
pub const fn lanes<M: Machine>() -> u32 {
    xlen::<M>() / 8
}

/// The alignment a word access needs, as a count of trailing zero bits — `DataAlign`.
pub const fn data_align<M: Machine>() -> u32 {
    lanes::<M>().trailing_zeros()
}

/// Bytes in an instruction: the one number an encoding declares about itself.
pub const fn fetch<M: Machine>() -> u32 {
    M::INSTR / 8
}

/// The alignment an instruction fetch needs, derived from the instruction width.
pub const fn fetch_align<M: Machine>() -> u32 {
    fetch::<M>().trailing_zeros()
}

/// The highest address in the machine, plus one.
pub const fn space<M: Machine>() -> u64 {
    addr_space(M::Shape::ADDR)
}

/// A clock domain, as a type.
///
/// The marker is the identity; [`Domain::CLOCK`] is the one place the domain's name, source and
/// rate are written, and everything else reads it through the trait — `hal::ClockDomain`'s two
/// consts, the top's wiring (`views::core_top`), the generated per-domain constants. A reader that
/// names a domain takes the *type*, so a domain that is not in the table is a compile error rather
/// than a string that matched nothing at render time.
pub trait Domain {
    /// The edge: where it comes from, how fast, and what it is called in the machine's table.
    const CLOCK: Clock<'static>;
}

/// Every machine's clock domains, as types.
///
/// Each machine's table is built from these, so a name cannot drift from the type that carries it
/// — and two domains are two types even if their rates ever coincide. The same move as
/// `Riscv<WORD, ADDR>`: identity is the type, and the numbers are what you print.
pub mod domains {
    use super::{clock, pin, pll_output, Clock, Domain};

    pub mod crawdad {
        use super::*;
        /// The CPU, the bus and every device on it.
        pub struct Core;
        /// The video generator, and nothing else.
        pub struct Pixel;

        impl Domain for Core {
            const CLOCK: Clock<'static> = clock("core", pin("clk_74a", 74_250_000).ball("V15"))
                .doc("The CPU, the bus and every device on it run here.");
        }
        impl Domain for Pixel {
            const CLOCK: Clock<'static> = // The carrier's PLL, not a pin: `mf_pllbase` takes `clk_74a` and generates
            // `clk_core_12288`. 74.25/12.288 is 6.04, so no integer ratio could say it, and a
            // pin that is not a port is a fact Quartus can never constrain.
            clock("pixel", pll_output("mf_pllbase", "clk_core_12288", 12_288_000)).doc(
                "The video generator only. It talks to the CPU through the framebuffer.",
            );
        }
    }

    pub mod virt {
        use super::*;
        /// QEMU's `virt` machine: the emulator's clock is nominal, and saying so is better than
        /// inventing a rate. The table wants a domain because every region names one.
        pub struct Core;
        impl Domain for Core {
            const CLOCK: Clock<'static> = clock("core", pin("emulated", 1_000_000_000))
                .doc("QEMU's nominal rate. Nothing measures it; the emulator does not run in time.");
        }
    }

    pub mod hifive {
        use super::*;
        pub struct Core;
        impl Domain for Core {
            const CLOCK: Clock<'static> = clock("core", pin("coreclk", 1_000_000_000))
                .doc("1 GHz from the on-board PLL; one domain for all four harts.");
        }
    }

    pub mod mos {
        use super::*;
        pub struct Core;
        impl Domain for Core {
            const CLOCK: Clock<'static> = clock("core", pin("clk", 1_790_000))
                .doc("1.79 MHz, the 6502's clock.");
        }
    }
}

/// One impl per domain, and the numbers come from the clock the domain declares — so the type and
/// the table are the same fact seen twice, not two facts.
macro_rules! typed_domain {
    ($($t:ty),* $(,)?) => {
        $(
            impl hal::ClockDomain for $t {
                const NAME: &'static str = <Self as Domain>::CLOCK.name;
                // The clock answers for itself: no machine and no index, because the rate is
                // already a property of the clock the marker holds.
                const HZ: u32 = <Self as Domain>::CLOCK.hz();
            }
        )*
    };
}

typed_domain!(
    domains::crawdad::Core,
    domains::crawdad::Pixel,
    domains::hifive::Core,
    domains::mos::Core,
);

/// What one core implements: the width, and the extensions beyond the integer base.
///
/// This is a different fact from the ISA table in `riscv/isa`, and the difference is the point. The
/// table says what an instruction *means*: `mul` is a row because the decoder must decode it and
/// the simulator must run it. This says which of those rows a *core* retires. Without the split,
/// "the compiler may emit `mul`" is a claim nobody makes and nothing checks — `docs/generated/CPU.md`
/// promised M for a core that traps it, and the kernel was one line from being moved to
/// `riscv32im` on the strength of the promise, which would emit `mul` writing a destination
/// register the silicon never fills.
///
/// `soc targets` is the check: everything the rustc target says it has must be something this
/// declaration says the machine implements.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Isa {
    /// Bits in a register.
    width: u16,
    /// One bit per implemented extension.
    exts: u32,
}

/// An extension a core may implement, beyond the integer base.
///
/// The base is not a variant: every machine here has it, so `Isa::rv32()` already means RV32I and a
/// core cannot be written down without one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ext {
    M,
    A,
    F,
    D,
    C,
    V,
    Zicsr,
    Zifencei,
}

impl Ext {
    /// The bit this extension takes in an [`Isa`]. One bit each, so the set stays a `u32` and the
    /// whole declaration stays const.
    const fn bit(self) -> u32 {
        1 << self as u32
    }

    /// How the extension is spelled in prose and in a target triple.
    pub const fn as_str(self) -> &'static str {
        match self {
            Ext::M => "m",
            Ext::A => "a",
            Ext::F => "f",
            Ext::D => "d",
            Ext::C => "c",
            Ext::V => "v",
            Ext::Zicsr => "zicsr",
            Ext::Zifencei => "zifencei",
        }
    }
}

impl Isa {
    /// RV32I: a 32-bit integer core with nothing beyond the base.
    pub const fn rv32() -> Isa {
        Isa { width: 32, exts: 0 }
    }

    /// RV64I.
    pub const fn rv64() -> Isa {
        Isa { width: 64, exts: 0 }
    }

    /// The same core with one more extension.
    pub const fn with(self, ext: Ext) -> Isa {
        Isa {
            exts: self.exts | ext.bit(),
            ..self
        }
    }

    /// Zicsr: the CSRs the trap model is built on, and the one extension every machine here has.
    pub const fn zicsr(self) -> Isa {
        self.with(Ext::Zicsr)
    }

    /// Zifencei: `fence.i`, which a machine with a write-back cache needs and this one does not.
    pub const fn zifencei(self) -> Isa {
        self.with(Ext::Zifencei)
    }

    pub const fn has(self, ext: Ext) -> bool {
        self.exts & ext.bit() != 0
    }

    /// Bits in a register.
    pub const fn width(self) -> u16 {
        self.width
    }

    /// The ISA in the words a manual uses: `rv32i + zicsr`, `rv64imafdc + zicsr + zifencei`.
    ///
    /// Runtime only — it builds a `String`, which the kernel's build has no allocator for — and
    /// only ever for prose, so the manual states the ISA the machine declares instead of retyping
    /// it.
    #[cfg(feature = "std")]
    pub fn claim(self) -> String {
        let mut out = format!("rv{}i", self.width);
        for ext in [Ext::M, Ext::A, Ext::F, Ext::D, Ext::C, Ext::V] {
            if self.has(ext) {
                out.push_str(ext.as_str());
            }
        }
        for ext in [Ext::Zicsr, Ext::Zifencei] {
            if self.has(ext) {
                out.push_str(" + ");
                out.push_str(ext.as_str());
            }
        }
        out
    }
}

/// What is cast: the word, the address, the instruction, the bus, the page, the counter, and every
/// number that follows from them.
///
/// Declared: the shape — the word and the address — the instruction width, the bus width, the page,
/// the counter. Derived: everything else, and each derived number is a place where 64 bits lands
/// for free.
///
/// Nothing here is where a part *landed*: a machine has a shape before it has a table, and a view
/// that only draws the word should not have to have one. Placement is [`Board`].
pub trait Machine: Sized {
    /// Declared: the word, as a type. `Word<32>` is this machine's.
    ///
    /// The address is the second parameter of the shape (`Riscv<64, 56>`), so a machine whose
    /// pointer is wider or narrower than its word says so in one place.
    type Shape: Shape;

    /// Declared: bits in an instruction.
    const INSTR: u32 = 32;
    /// Declared: bits the bus moves in one transfer.
    const BUS: u32 = 32;
    /// Declared: bytes in a page. There is no page table yet; the number is still the machine's.
    const PAGE: u32 = 4096;
    /// Declared: bits in the timer's counter.
    const COUNTER: u32 = 64;

    /// Declared: what this core implements.
    ///
    /// `None` is a machine that is not a RISC-V core at all — the 6502 sketch — and every reader
    /// has to handle that answer rather than assume one. The Pocket's answer is RV32I + Zicsr
    /// because that is what `riscv/src/core.spade` retires; the M and A rows in the table decode
    /// and trap.
    const ISA: Option<Isa>;

    /// Declared: the rustc target this machine is built for; `None` when rustc cannot build for
    /// it.
    ///
    /// One place. `soc kernel`, the gate's kernel-target step and `soc targets` all read this, so
    /// the triple is not a string copied into three jobs — and the target cannot drift from the
    /// ISA beside it without `soc targets` saying so.
    const TARGET: Option<&'static str>;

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

    /// The picture this machine produces, if it produces one.
    ///
    /// A resolution is a machine fact, not a packaging one: the counters in the Spade and the
    /// scaler mode the board reports are the same two numbers, and nothing was tying them.
    const VIDEO: Option<Video> = None;
    /// Whether this machine is built into RTL here: every `mmio` region must then name the Spade
    /// module that answers. A sketch machine (`false`) may describe hardware we have no RTL for.
    const BUILDABLE: bool = false;
}

/// Where it landed: the machine's name, its table, and the regions, interrupts and clocks in it.
///
/// A board is a machine that exists somewhere. Everything here is placement — an address, a
/// clock domain, the rank a region took among its neighbours — so it is read by the views that
/// draw the table, the wiring that binds it, and the checker that validates it, and by nothing
/// that only needs the shape.
pub trait Board: Machine {
    const NAME: &'static str;
    const DOC: &'static str;

    /// The table, built by the machine's `init`.
    const TABLE: crate::cap::Table;
    /// The units of bus decode, in the order the docs and the decode present them.
    const REGIONS: &'static [Region];
    const IRQS: &'static [Irq];
    /// Every clock the machine runs on. A region names one; nothing runs on a clock that is
    /// not here.
    const CLOCKS: &'static [&'static Clock<'static>];

    /// The console *part* this machine has. The table says where it is; this says what it is, and
    /// `wire` checks the region against `Console::BYTES` so a window too small for its driver is a
    /// build failure rather than a truncated register write.
    type Console: hal::ConsoleDevice;
    /// The timer part this machine has, for the same reason.
    type Timer: hal::TimerDevice;
    /// Where a character comes from. [`hal::NoInput`] for a machine that has no input port at all —
    /// which is a fact about the board, and better said here than discovered as a register that
    /// reads zero for ever.
    type Input: hal::InputDevice;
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
/// A derived clock **borrows its parent**, so the tree is the borrow graph and an invalid one
/// cannot be written down: a dangling parent has no value to borrow, and two clocks that feed each
/// other is `E0391: cycle detected`. The rate is then a consequence, computed by walking back to
/// a pin — there is no second place for it to disagree with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock<'a> {
    pub name: &'static str,
    pub source: Source<'a>,
    pub doc: &'static str,
}

/// Where an edge comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    /// Straight from a pin, which has a rate: a pin is not a free parameter, and two clocks that
    /// name the same pin have to agree about it.
    ///
    /// `ball` is the package ball the pad is placed on — the physical end of the same fact, and
    /// `None` for a machine whose pins are nominal (an emulator has no package to place one on).
    /// `Source::ball` is how it is written; the `qsf` that also has to state it is checked against
    /// the table rather than believed.
    Pin {
        pin: &'static str,
        ball: Option<&'static str>,
        hz: u32,
    },
    /// From the clock it borrows: out = in * mult / div.
    Pll {
        from: &'a Clock<'a>,
        mult: u32,
        div: u32,
    },
    /// A clock a PLL in the carrier's top generates. The rate is declared, because the ratio is
    /// the wizard's and may be fractional; the honest thing the table can name is the output.
    PllOutput {
        instance: &'static str,
        output: &'static str,
        hz: u32,
    },
}

impl Source<'_> {
    /// The package ball this pin is on.
    ///
    /// A ball is a property of a pin and nothing else has one: a PLL output is a net inside the
    /// fabric, and saying it had a ball would be a fact about the device that is not true.
    pub const fn ball(self, ball: &'static str) -> Self {
        match self {
            Source::Pin { pin, hz, .. } => Source::Pin {
                pin,
                ball: Some(ball),
                hz,
            },
            _ => panic!("only a pin is on a ball"),
        }
    }
}

pub const fn clock<'a>(name: &'static str, source: Source<'a>) -> Clock<'a> {
    Clock {
        name,
        source,
        doc: "",
    }
}

/// A source that is a pin at a rate, which is most of them.
pub const fn pin(pin: &'static str, hz: u32) -> Source<'static> {
    Source::Pin {
        pin,
        ball: None,
        hz,
    }
}

/// A PLL in the carrier's top, and the output that becomes a clock.
pub const fn pll_output(
    instance: &'static str,
    output: &'static str,
    hz: u32,
) -> Source<'static> {
    Source::PllOutput {
        instance,
        output,
        hz,
    }
}

impl Clock<'_> {
    /// The rate, derived all the way back to a pin.
    pub const fn hz(&self) -> u32 {
        match self.source {
            Source::Pin { hz, .. } => hz,
            Source::Pll { from, mult, div } => from.hz() * mult / div,
            Source::PllOutput { hz, .. } => hz,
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
///
/// Every address here is **physical and directly addressable** — the core puts it on the bus and a
/// chip select answers. That holds because neither machine in this table has paging.
///
/// # Here be page tables
///
/// A machine whose addresses are virtual cannot be described by this type. On x86-64 and AArch64 a
/// device is unreachable until a translation exists, so the first thing such a machine needs is a
/// page-table driver, not a console — and `Region` would then mean *virtual* on the kernel's side
/// and *physical* on the device's, with frames in between. `hal::protection::Region` already means
/// virtual (see `docs/protection-x86-64.md`, `docs/protection-aarch64.md`): two different types
/// share one name, and conflating them is the bug this warning exists to prevent.
#[derive(Clone, Copy)]
pub struct Region {
    pub capability: crate::cap::CapabilityInfo,
    /// The instance's rank among regions of the same capability, by ascending base. Derived by
    /// `Table::finish`, never written by hand.
    pub index: u16,
    pub base: isa::Addr,
    pub size: u32,
    pub kind: Kind,
    /// Requested protection policy, independent of register access and bus behavior.
    /// This does not install or imply hardware enforcement.
    pub rights: Option<Rights>,
    pub doc: &'static str,
    pub registers: &'static [Register],
    /// The accessors of this region: who touches it, how wide, and what the memory has to be.
    pub ports: &'static [Port],
    /// The Spade entity that serves this region on the bus, as a module path
    /// (`console::console`). `None` means the table declares the region but nothing
    /// answers for it yet.
    pub device: Option<&'static str>,
    /// Which clock this region is synchronous to. `None` means the machine's first clock.
    ///
    /// The clock itself, not its name: a region on a clock the machine does not have is a
    /// reference to something that is not in `Board::CLOCKS`, which the validator can still
    /// refuse, and there is nowhere left to misspell `"pixel"`.
    pub clock: Option<&'static Clock<'static>>,
    /// Does this region's entity take the carrier's **pad** word as well as the bus?
    ///
    /// The bus hands every device the same seven ports; a pad is the one thing a device can need
    /// that is not on the bus at all — it is where a *person* is, and on this carrier that is
    /// `cont1_key`, sixteen buttons the APF collects from whatever is plugged in. The flag is a
    /// `bool` rather than a width because the width is the carrier's, not the device's: [`PAD`].
    pub pad: bool,
}

impl Region {
    pub(crate) const EMPTY: Region = Region {
        capability: crate::cap::CapabilityInfo { key: "", name: "" },
        index: 0,
        base: isa::Addr(0),
        size: 0,
        kind: Kind::Ram,
        rights: None,
        doc: "",
        registers: &[],
        ports: &[],
        device: None,
        clock: None,
        pad: false,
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

    pub const fn rights(mut self, rights: Rights) -> Self {
        self.rights = Some(rights);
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

    /// Declare who touches this region, and how.
    pub const fn ports(mut self, ports: &'static [Port]) -> Self {
        self.ports = ports;
        self
    }

    /// Put this region in a clock domain other than the machine's first.
    pub const fn clock(mut self, clock: &'static Clock<'static>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// The region's derived name: capability key plus its rank by base.
    #[cfg(feature = "std")]
    pub fn name(&self) -> String {
        format!("{}{}", self.capability.key, self.index)
    }

    /// Last address inside the region.
    pub const fn end(&self) -> isa::Addr {
        // `base + size` may be exactly the top of the address space, so subtract first.
        isa::Addr(self.base.get() + (self.size as u64 - 1))
    }
}

pub const fn region(name: &'static str) -> Region {
    Region {
        capability: crate::cap::CapabilityInfo {
            key: name,
            name,
        },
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

// The interrupt vocabulary is `hal`'s: a cause is the ISA's idea and a source is a
// controller's, and the PLIC driver lives there. Re-exported so the table reads the same.
pub use hal::{Cause, IrqSource};

/// An interrupt source.
///
/// **The cause is a [`Cause`] and the controller's number is a [`Source`], and they are different
/// types on purpose.** The FU540's UART0 is *source 4* in the PLIC and arrives at the core as
/// `mcause` **11** (machine external); this table once wrote 10 as a cause, and the compiler could
/// not see the difference. Now it can, and [`Irq::via`] is the only way to describe a sourced
/// interrupt — which also settles its cause, because on RISC-V everything a controller routes is
/// external.
///
/// The number 4 is the board's, and the board's device tree is what says so — a row that names a
/// source gets checked against it, because a source is the one fact in a row that no address can
/// corroborate.
#[derive(Clone, Copy)]
pub struct Irq {
    pub name: &'static str,
    /// The `mcause` code, for an interrupt the core raises directly.
    pub cause: Option<Cause>,
    /// The controller's number, for one that arrives through a controller.
    pub source: Option<IrqSource>,
    pub doc: &'static str,
}

impl Irq {
    const EMPTY: Irq = Irq {
        name: "",
        cause: None,
        source: None,
        doc: "",
    };

    /// A cause the core raises itself: the timer, the software interrupt.
    pub const fn cause(mut self, cause: Cause) -> Self {
        self.cause = Some(cause);
        self
    }

    /// A source that arrives through a controller. Settles the cause too: a routed interrupt is
    /// `mcause` machine external, so nobody has to remember the 11.
    pub const fn via(mut self, source: IrqSource) -> Self {
        self.source = Some(source);
        self.cause = Some(Cause::MACHINE_EXTERNAL);
        self
    }

    pub const fn doc(mut self, doc: &'static str) -> Self {
        self.doc = doc;
        self
    }

    /// The `mcause` code, or 0 for an interrupt with no cause — which the validator refuses.
    pub const fn code(self) -> u32 {
        match self.cause {
            Some(cause) => cause.get(),
            None => 0,
        }
    }
}

pub const fn irq(name: &'static str) -> Irq {
    Irq { name, ..Irq::EMPTY }
}

/// The controller source a board names `name`.
///
/// The kernel asks for `"console"` and gets the number the table holds, so the number is written once
/// — in the row — and a caller cannot carry another board's number across. That is not hypothetical:
/// this row said 10, which is `virt`'s 16550 and the FU540's GPIO3, and the kernel's own copy of it
/// said 10 as well, so the two agreed with each other and with neither datasheet.
///
/// Panics at compile time if the board does not name that interrupt, or names it without a
/// controller source — a `const` is evaluated in the build, so a typo is a build error.
pub const fn source_of<B: Board>(name: &'static str) -> IrqSource {
    let mut i = 0;
    while i < B::IRQS.len() {
        if same(B::IRQS[i].name, name) {
            return match B::IRQS[i].source {
                Some(source) => source,
                None => panic!("source_of: that interrupt has a cause, not a controller source"),
            };
        }
        i += 1;
    }
    panic!("source_of: the board's table does not name that interrupt")
}

/// `str` equality in a `const fn`, which has no `PartialEq` to call.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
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
    /// Read-only. Every register in the table is `rw` today, so the variants earn their keep on
    /// the ports, where a one-way accessor is the common case.
    Ro,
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

    /// Whether this accessor changes the memory. A write port is what the generated RAM must have
    /// exactly one of; a read port is a second consumer the primitive may not be able to serve.
    pub const fn writes(self) -> bool {
        matches!(self, Access::Rw | Access::Wo)
    }
}

/// One accessor of a region: who touches it, how wide, and what the memory has to be.
///
/// The width and granularity are why the program memory is four byte-lane memories: a 32-bit port
/// with byte granularity cannot be a single word-wide RAM, because a byte store would become a
/// read-modify-write. The latency says whether the view may read combinationally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub name: &'static str,
    /// The clock it is synchronous to. `None` is the machine's first clock.
    pub clock: Option<&'static Clock<'static>>,
    pub access: Access,
    /// Bits per transfer.
    pub width: u32,
    /// Bits writable at once: 8 of a 32-bit word is why the RAM has four lanes.
    pub granularity: u32,
    /// Cycles from request to data. 0 is a combinational read.
    pub latency: u32,
}

/// A read-write, word-wide, byte-granular, combinational port, which is the bus.
pub const fn port(name: &'static str) -> Port {
    Port {
        name,
        clock: None,
        access: Access::Rw,
        width: 32,
        granularity: 8,
        latency: 0,
    }
}

impl Port {
    pub const fn read(mut self) -> Self {
        self.access = Access::Ro;
        self
    }

    pub const fn write(mut self) -> Self {
        self.access = Access::Wo;
        self
    }

    pub const fn clock(mut self, clock: &'static Clock<'static>) -> Self {
        self.clock = Some(clock);
        self
    }

    pub const fn width(mut self, width: u32) -> Self {
        self.width = width;
        self
    }

    pub const fn granularity(mut self, granularity: u32) -> Self {
        self.granularity = granularity;
        self
    }

    pub const fn latency(mut self, latency: u32) -> Self {
        self.latency = latency;
        self
    }
}

/// The machine this repository builds.
pub struct Pocket;

// The devices the Pocket answers for. Each is a register map; the board only names windows.

/// Console.
#[device(spade = "console::console")]
pub struct Console;

/// CLINT-shaped 64-bit counter and compare register.
#[device(spade = "timer::timer")]
pub struct Timer {
    /// Free-running counter, incremented every clock.
    mtime: u64,
    /// The timer interrupts when mtime >= mtimecmp.
    mtimecmp: u64,
}

/// Write a byte and the machine halts with it as its exit code.
#[device(spade = "exit::exit")]
pub struct Exit;

/// Sixteen shared 32-bit words.
#[device(spade = "mailbox::mailbox")]
pub struct Mailbox;

/// The pad: which buttons a person is holding, and which ones they just pressed.
///
/// The one device on this machine whose input does not come from the bus. `pocket` has a `keys`
/// port, the carrier drives it from the APF's `cont1_key`, and the bus hands it to the device whose
/// row says `pad` — this one. Everything else about it is a register, so a kernel reads it the way
/// it reads anything: the word is the buttons pressed *since the last read*, and reading clears it.
///
/// A press is an edge, not a level, because that is what a keyboard is: holding a key is not typing
/// it again. The device keeps last cycle's word and ORs the rises into the pending register, which
/// is also the interrupt — so a kernel that never reads the word is interrupted once per press
/// rather than once per clock.
#[device(provides = "input", spade = "buttons::buttons", pad)]
pub struct Buttons {
    /// Buttons pressed since this was last read. Sixteen bits, one per button; reading clears it.
    #[ro]
    keys: u32,
}

/// System memory: a window with no register map of its own.
#[device(kind = Ram)]
pub struct Memory;

/// Writable kernel data and stack, physically separate from the program RAM.
#[device(kind = Ram, spade = "dataram::dataram")]
pub struct Dataram;

/// The bus's accessor: the CPU's single port, word-wide and byte-granular.
///
/// The **latency** is the second fact a port carries, and the table used to state it wrongly: every
/// region declared `latency(0)`, including the three RAM windows, whose read is registered inside
/// the byte lane because that is the shape an M10K infers. A core that believed the declaration and
/// a core that believed the RTL disagreed by a cycle, which is a hang rather than a wrong answer.
const CPU_PORT: Port = port("cpu").width(32).granularity(8);

/// A RAM window: the read register makes it one cycle, not combinational.
pub const RAM_PORTS: &[Port] = &[CPU_PORT.latency(1)];

/// An MMIO device: it answers in the cycle it is asked. The console emits its byte then, the exit
/// port halts then, and the timer's counters are registers read combinationally at the address.
pub const MMIO_PORTS: &[Port] = &[CPU_PORT.latency(0)];

/// The text layer: the top 320x120 of the 320x240 picture, one bit per pixel, 40 bytes a row.
///
/// Text, not a picture: 40 columns of 15 8x8 cells is 4,800 bytes, which fits the block RAM this
/// machine has, where a 320x240 8bpp buffer (76,800 bytes) would have to live in the DRAM window
/// nothing answers yet. The kernel draws the glyphs and the video reads one bit per pixel; a font
/// in the pixel domain would be a ROM and a fetch per pixel that the kernel could not change. The
/// bottom half of the picture stays the video's gradient, so a broken scanout cannot hide behind
/// the text. Its own generated memory answers here and starts blank; what is missing is the other
/// end, the video entity reading it, which is the next slice.
#[device(kind = Ram, spade = "framebuffer::framebuffer")]
pub struct Framebuffer;

impl Pocket {
    /// Register the Pocket's windows. The table is threaded into each device's `init`.
    ///
    /// Every wired region declares its accessor and that accessor's latency, because the two kinds
    /// answer on different cycles: a RAM window registers its read, an MMIO device answers in the
    /// cycle it is asked. Leaving the MMIO ones out was how the table came to state that the whole
    /// bus is combinational.
    const fn init(t: &mut cap::Table) {
        // The program, text layer and writable kernel data are separate RAM instances.
        Memory::init_device::<cap::At<0x0000_0000, { 8 * KiB }>>(
            t,
            Rights::new(true, false, true),
            Some("bram::bram"),
        ).ports = RAM_PORTS;
        // TODO(#38): the video entity reads this window instead of drawing its gradient. It scans
        // in the pixel clock domain while the CPU writes in the core domain, and
        // `riscv/verify/run.sh` asserts the pattern cycle for cycle, so it is its own slice.
        Framebuffer::init::<cap::At<0x0000_2000, { 8 * KiB }>>(t, Rights::new(false, true, false))
            .ports = RAM_PORTS;
        Dataram::init::<cap::At<0x0000_4000, { 8 * KiB }>>(t, Rights::new(true, true, false))
            .ports = RAM_PORTS;
        Console::init::<cap::At<0x8000_0000, { 4 * KiB }>>(t, Rights::new(false, true, false))
            .ports = MMIO_PORTS;
        Timer::init::<cap::At<0x8004_0000, { 4 * KiB }>>(t, Rights::new(true, true, false))
            .ports = MMIO_PORTS;
        Exit::init::<cap::At<0x8000_1000, { 4 * KiB }>>(t, Rights::new(false, true, false))
            .ports = MMIO_PORTS;
        Mailbox::init::<cap::At<0x8008_0000, { 4 * KiB }>>(t, Rights::new(true, true, false))
            .ports = MMIO_PORTS;
        // The pad, which is read-only because nothing on the bus can press a button.
        Buttons::init::<cap::At<0x800c_0000, { 4 * KiB }>>(t, Rights::new(true, false, false))
            .ports = MMIO_PORTS;
        // The DDR window nothing answers yet: declared, so an access there waits rather than
        // landing somewhere else, and with no port because there is no accessor to describe.
        Memory::init::<cap::At<0x9000_0000, { 64 * MiB }>>(t, Rights::new(true, true, false));
    }
}

impl Machine for Pocket {
    type Shape = Riscv<32>;

    /// RV32I + Zicsr, which is what the Spade core retires. `core.spade` traps `Op::Mul`..`Remu`
    /// and every atomic until the multiplier, the divider and a read-modify-write bus land, so
    /// declaring M here would be a promise the compiler would keep on the silicon's behalf.
    const ISA: Option<Isa> = Some(Isa::rv32().zicsr());
    /// The target that expresses that ISA and nothing more: `riscv32im` would emit `mul`.
    const TARGET: Option<&'static str> = Some("riscv32i-unknown-none-elf");

    const VIDEO: Option<Video> = Some(video(320, 240, (4, 3)));
    const BUILDABLE: bool = true;
}

impl Board for Pocket {
    const NAME: &'static str = "pocket";

    const DOC: &'static str =
        "A 32-bit RISC-V machine on a Cyclone V. One address space, a handful of devices, \
         no memory management: the kernel is trusted and so is everything it runs.";

    const TABLE: cap::Table = {
        let mut t = cap::Table::new();
        Self::init(&mut t);
        t.finish()
    };

    const REGIONS: &'static [Region] = Self::TABLE.regions();

    const IRQS: &'static [Irq] = &[
        irq("timer")
            .cause(Cause::MACHINE_TIMER)
            .doc("Layout timer interrupt; mcause reads 0x8000_0007."),
        // The pad's line is the core's external interrupt, and there is no controller between: a
        // button press raises `mip.MEIP` directly, which is why the row has a cause and no source.
        // This is the first interrupt on this machine that a *person* causes.
        irq("input")
            .cause(Cause::MACHINE_EXTERNAL)
            .doc("A button was pressed: mcause reads 0x8000_000b, and the word says which."),
    ];

    const CLOCKS: &'static [&'static Clock<'static>] = &[
        &domains::crawdad::Core::CLOCK,
        &domains::crawdad::Pixel::CLOCK,
    ];

    // Our own RTL, so our own parts: a console register that transmits on a write, and a counter
    // and compare at the bottom of a 16-byte window.
    type Console = hal::ByteConsole<'static>;
    type Timer = hal::TimerPort<'static>;
    // The pad: sixteen buttons from the carrier, edge-detected in the device, so a press is a byte
    // and an interrupt rather than a level to sample. It was `NoInput` while `pocket` had no port
    // for one; now it has exactly one, and it is where a person is.
    type Input = hal::ButtonInput<'static>;
}

// A machine that cannot exist does not compile. The const evaluator cannot format, so the
// build reports only this message — `cargo test --lib` runs with this assertion
// switched off and names the offending region instead.
#[cfg(not(test))]
const _: () = assert!(
    crate::validate::check::<Pocket>().is_ok(),
    "riscv/soc/src/machine.rs: the machine table is invalid (cargo test --lib says why)"
);

/// The text layer is a claim about *this* picture: as wide as it, no taller than it, and no wider
/// than a cell divides evenly. A machine whose geometry disagrees does not build, which is the
/// only way the display's constants and `VIDEO` can be kept from drifting.
#[cfg(not(test))]
const _: () = {
    let picture = match Pocket::VIDEO {
        Some(picture) => picture,
        None => panic!("the display needs a picture to be drawn on"),
    };
    assert!(
        hal::Display::WIDTH == picture.width as u32,
        "the text layer is not as wide as the picture"
    );
    assert!(
        hal::Display::HEIGHT <= picture.height as u32,
        "the text layer is taller than the picture"
    );
};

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
    /// Eight data bits and no tag: a computed value, not an `Option`.
    Octet,
    Byte,
}

impl Repr {
    /// Bits in the packed struct. `Option<T>` is a tag plus a payload, and a word is
    /// whatever the bus is declared to be.
    pub const fn bits(self, bus: u32) -> u32 {
        match self {
            Repr::Bool => 1,
            Repr::Word => bus,
            Repr::Octet => 8,
            Repr::Byte => 9,
        }
    }

    /// How the field is spelled in Spade. A word is whatever the machine's word is, asked for
    /// rather than assumed.
    pub fn spade(self, word: &str) -> &str {
        match self {
            Repr::Bool => "bool",
            Repr::Word => word,
            Repr::Octet => "uint<8>",
            Repr::Byte => "Option<uint<8>>",
        }
    }

    pub const fn note(self) -> &'static str {
        match self {
            Repr::Bool => "a single wire",
            Repr::Word => "whatever you asked for",
            Repr::Octet => "eight data bits",
            Repr::Byte => "a flag bit and 8 data bits",
        }
    }
}

pub const fn field(name: &'static str, repr: Repr) -> Field {
    Field { name, repr }
}

/// What every device returns to the bus. Order is the packing order, most significant first.
/// The machine's own top-level entity, as the hardware sees it: what `machine.spade`'s `SocOut`
/// packs, first field most significant.
///
/// This is the one place the carrier's Verilog meets the Spade, so it is data rather than a
/// comment: `views/core_top.rs` writes the instance from it, and the width it sums is checked
/// against the compiled module when the Verilog is there.
pub const MACHINE_OUT: &[Field] = &[
    field("tx", Repr::Byte),
    field("halt", Repr::Byte),
    field("trap", Repr::Bool),
];

/// The video entity's output, in the order `main.spade`'s `VideoOut` declares its fields.
pub const VIDEO_OUT: &[Field] = &[
    field("r", Repr::Octet),
    field("g", Repr::Octet),
    field("b", Repr::Octet),
    field("de", Repr::Bool),
    field("vs", Repr::Bool),
    field("hs", Repr::Bool),
];

pub const DEVICE_OUT: &[Field] = &[
    field("ready", Repr::Bool),
    field("rdata", Repr::Word),
    field("irq", Repr::Bool),
    field("tx", Repr::Byte),
    field("halt", Repr::Byte),
];

/// How many buttons the carrier's pad reports.
///
/// The APF's `cont1_key` is 32 bits and only the low sixteen are buttons — the top nibble says what
/// kind of pad player 1 is, which is a fact about the *host*, not a key a person pressed. So the
/// machine takes the sixteen, and every pad region is this wide because there is one wire.
pub const PAD: u32 = 16;

/// Total width of the packed `DeviceOut`.
pub const fn bus_bits(bus: u32) -> u32 {
    packed_bits(DEVICE_OUT, bus)
}

/// What the *bus* hands back, which is not what a device hands back.
///
/// The two shapes were identical until the bus's `irq` stopped being a wire. It is a mask now —
/// one bit per `mcause` code, so every device's line lands where `mip` has a name for it — and a
/// bench that sliced the bus's packed output with `DeviceOut`'s offsets read the mask as a single
/// bit and every field above it as shifted. `tb_bus` caught it in one run; this list is why it
/// cannot happen twice, because the offsets come from a declaration instead of from a belief that
/// the two structs look alike.
pub const BUS_OUT: &[Field] = &[
    field("ready", Repr::Bool),
    field("rdata", Repr::Word),
    field("irq", Repr::Word),
    field("tx", Repr::Byte),
    field("halt", Repr::Byte),
];

/// The width of a packed struct: the sum of its fields, which is what a port declaration needs.
pub const fn packed_bits(fields: &[Field], bus: u32) -> u32 {
    let mut i = 0;
    let mut sum = 0;
    while i < fields.len() {
        sum += fields[i].repr.bits(bus);
        i += 1;
    }
    sum
}

// ===== the bus and the CPU, derived from the table instead of declared beside it ==============
//
// `Machine::BUS` said how wide a transfer is, and every region's `Port` said it again — the same
// fact in two places, which is the shape this crate keeps paying for. Worse, the ports declare a
// **latency** that nothing read: the console answers in the cycle it is asked and the RAMs answer
// the next, and a core that assumed one of those got it wrong. That was a real hang, not a
// hypothetical.
//
// These are the derivations. The declaration is checked against them rather than trusted.

/// The widest transfer any region's ports declare — what the bus has to be.
///
/// A port wider than this would need a bus the machine does not have, and
/// [`tests::the_bus_is_the_machines_bus`] fails if `Machine::BUS` disagrees.
pub const fn declared_bus_width<M: Board>() -> u32 {
    let mut widest = 0;
    let mut i = 0;
    while i < M::REGIONS.len() {
        let ports = M::REGIONS[i].ports;
        let mut p = 0;
        while p < ports.len() {
            if ports[p].width > widest {
                widest = ports[p].width;
            }
            p += 1;
        }
        i += 1;
    }
    widest
}

/// How many accessors the machine declares, counting duplicates.
///
/// Not the bus's port count — that is `BUS_PORTS` — but the number of *declared* accessor
/// relationships, which is what a view drawing who touches what needs.
pub const fn declared_ports<M: Board>() -> usize {
    let mut count = 0;
    let mut i = 0;
    while i < M::REGIONS.len() {
        count += M::REGIONS[i].ports.len();
        i += 1;
    }
    count
}

/// The shortest and longest latency any declared port has, in cycles.
///
/// A core that waits for `ready` does not need this number. A core that assumes a fixed latency
/// does, and the spread is the whole difficulty: `(0, 1)` means some device answers in the cycle
/// it is asked and some answers the next, so an assumption of either is wrong for half the
/// machine. This is the fact the table had and the RTL ignored.
pub const fn declared_latencies<M: Board>() -> (u32, u32) {
    let mut low = u32::MAX;
    let mut high = 0;
    let mut seen = false;
    let mut i = 0;
    while i < M::REGIONS.len() {
        let ports = M::REGIONS[i].ports;
        let mut p = 0;
        while p < ports.len() {
            let latency = ports[p].latency;
            if latency < low {
                low = latency;
            }
            if latency > high {
                high = latency;
            }
            seen = true;
            p += 1;
        }
        i += 1;
    }
    if seen {
        (low, high)
    } else {
        (0, 0)
    }
}

/// The word the CPU runs on, taken from the machine rather than declared again.
///
/// The kernel's `Core` marker used to be a unit struct whose doc claimed it was "the CPU, the bus
/// and every device on it" — three things modelled by one name and one clock. This is the half of
/// that claim that can be a fact: the width is the table's, not the marker's.
pub const fn cpu_word<M: Machine>() -> u32 {
    M::XLEN
}

/// The alignment an instruction fetch needs for this CPU, from the instruction width.
///
/// Declared once, in [`Machine::FETCH_ALIGN`], and re-exported here so a marker reads it from the
/// machine instead of repeating a number.
pub const fn cpu_fetch_align<M: Machine>() -> u32 {
    M::FETCH_ALIGN
}

/// A second board, for the day the same description has to describe different silicon.
///
/// The SiFive HiFive Unleashed (FU540): four RV64GC cores, 8 GiB of DDR, a UART and a PLIC at the
/// addresses the ISA ecosystem expects. Nothing here is generated for it yet — the machine is not
/// the one this repository builds — but it is a `Board`, so every view already renders it, and the
/// places where it does not fit are the places where the abstraction is not yet general enough.
///
/// **This row is checked against the board's published device tree** — SiFive's `fu540-c000.dtsi`
/// and the Unleashed's own `.dts`, which is the table Linux boots from. That is not ceremony: the
/// row said UART0 was PLIC source 10 and the DTSI says 4, and since the kernel read its own copy of
/// 10, the two agreed with each other and with nothing else. With 4 the keyboard's interrupt fires,
/// so the polling fallback the kernel carries was covering a wrong number, not a gap in the model.
/// `the_row_is_the_boards_published_device_tree` is the test, and `riscv/soc/spec/dt.sh` fetches the
/// two files.
///
/// What it forces, and what is not done:
/// - **a memory window wider than a `u32`.** The board has 8 GiB and `Region::size` is a `u32`, so
///   the row maps 2 GiB of it and says so. `u64` is the fix, and it is a one-line change everywhere
///   that assumes a word — the addresses are already `isa::Addr`.
/// - **RV64.** `riscv/isa` is RV32I only. A second board needs the ISA to be a parameter
///   alongside the machine, which is the point of the table being data.
/// - **real devices.** The UART here has a register map from the manual, not from our RTL:
///   the first evidence that the device shape generalises past what we wrote ourselves.
pub struct Hifive;

/// Core local interrupts: the software poke, the timer compare, and the shared counter.
///
/// The FU540 manual puts `msip` at 0x0000, `mtimecmp[N]` at 0x4000 + 8·N and the shared `mtime` at
/// 0xBFF8, in a 64 KiB block of which the first 48 KiB is defined — 16 KiB of software interrupts
/// and 32 KiB of timer, whose last word is the counter. Each 64-bit register is two
/// naturally-aligned 32-bit halves on this bus and the order matters — low half first on a write,
/// high half first on a read, or a carry between the halves moves the value by 2³². `mtime` is here
/// as well as the compare because a driver that cannot read the counter cannot arm a deadline
/// against it.
#[device(provides = "timer")]
pub struct Clint {
    /// Software interrupt, written to poke another hart.
    #[at(0x0000)] msip0: u32,
    /// Timer compare for hart 0; the interrupt stays pending until this moves past `mtime`.
    #[at(0x4000)] mtimecmp0: u64,
    /// The shared counter the compare is held against.
    #[at(0xbff8)] #[ro] mtime: u64,
}

/// The console on the FU540, which is **not** a 16550: it is SiFive's own UART, and every
/// difference here is one that fails silently.
///
/// The register map is the FU540 manual's, and these are the four facts that cost a run each:
///
/// - **32-bit registers, naturally aligned.** A byte-wide access is not a narrower one, it is
///   unsupported: a byte read at offset 5 faults, because the map has gaps there.
/// - **`txdata` bit 31 reads back `FULL`, and writes are *ignored* while it is set.** So the port
///   is not "write a byte", it is "write a byte when there is room" — which is why a console that
///   only knows a width cannot drive this part.
/// - **`txctrl` bit 0 is `txen`, and it is 0 at reset.** A transmitter that is off accepts bytes
///   and drops them, which reads exactly like an image that never printed.
/// - **`div` is the baud divisor.** QEMU ignores it — emulated time is not line time — and a real
///   board needs it written before the first byte.
#[device(provides = "console")]
pub struct Uart {
    /// Transmit fifo. Write the byte into bits 7:0; bit 31 reads back `FULL`.
    txdata: u32,
    /// Receive fifo. Reading dequeues; bit 31 reads back `EMPTY`.
    #[at(0x04)] #[ro] rxdata: u32,
    /// Transmitter control: bit 0 `txen`, bit 1 `nstop`.
    #[at(0x08)] txctrl: u32,
    /// Receiver control: bit 0 `rxen`.
    #[at(0x0c)] rxctrl: u32,
    /// Interrupt enables, one bit per source.
    #[at(0x10)] ie: u32,
    /// Interrupt pending, the same bits as `ie`.
    #[at(0x14)] #[ro] ip: u32,
    /// Baud-rate divisor.
    #[at(0x18)] div: u32,
}

/// Platform-level interrupt controller: 53 sources, one enable bit each.
#[device]
pub struct Plic {
    /// Priority of source 1: one word per source, from 0x0. The FU540's UART0 is source **4**, so
    /// its priority word is at 0x10 — see the row's `IRQS`, and the device tree that settles it.
    #[at(0x4)] priority1: u32,
    /// Enable bits for hart 0, context 0.
    #[at(0x2000)] enable: u32,
}

impl Hifive {
    const fn init(t: &mut cap::Table) {
        Clint::init::<cap::At<0x0200_0000, { 64 * KiB }>>(t, Rights::new(true, true, false));
        Uart::init::<cap::At<0x1001_0000, { 4 * KiB }>>(t, Rights::new(true, true, false));
        // 64 MiB, which is the block the device tree declares — `reg = <0x0 0xc000000 0x0
        // 0x4000000>` — and QEMU's model too. The driver's highest register is context 1's claim at
        // 0x201_004, so this row used to say 4 MiB: a window that covered the registers and
        // understated the part.
        Plic::init::<cap::At<0x0c00_0000, { 64 * MiB }>>(t, Rights::new(true, true, false));
        // The board has 8 GiB, in two banks. This is a 2 GiB window into the first one, because a
        // `Region`'s size is a `u32` — see the note on `Hifive`.
        Memory::init::<cap::At<0x8000_0000, { 2 * GiB }>>(t, Rights::new(true, true, true));
    }
}

impl Machine for Hifive {
    type Shape = Riscv<64, 56>;

    /// RV64GC, which is what the four cores are: IMAFD, C, and the two extensions the G shorthand
    /// folded in and later split back out. A sketch, but its manual says exactly this.
    const ISA: Option<Isa> = Some(
        Isa::rv64()
            .with(Ext::M)
            .with(Ext::A)
            .with(Ext::F)
            .with(Ext::D)
            .with(Ext::C)
            .zicsr()
            .zifencei(),
    );
    /// The built-in target for that ISA. Nothing builds for it here; `soc targets` still checks
    /// that the compiler agrees with the declaration.
    const TARGET: Option<&'static str> = Some("riscv64gc-unknown-none-elf");
}

impl Board for Hifive {
    const NAME: &'static str = "hifive";

    const DOC: &'static str =
        "A SiFive HiFive Unleashed: four RV64GC cores, 2 GiB of DDR, and the devices the \
         ecosystem expects. A second board, kept in the table so the abstraction is tested \
         by something other than the machine it was written for.";

    const TABLE: cap::Table = {
        let mut t = cap::Table::new();
        Self::init(&mut t);
        t.finish()
    };

    const REGIONS: &'static [Region] = Self::TABLE.regions();

    const IRQS: &'static [Irq] = &[
        // The kernel asks for a timer *by name*, and here the timer is the CLINT's compare.
        // `mcause` code 7 is the ISA's machine-timer code — the same number the Pocket's table
        // takes from `isa::CAUSES` — so it is written once, in the table, and nowhere else.
        irq("timer")
            .cause(Cause::MACHINE_TIMER)
            .doc("Machine timer interrupt from the CLINT; mcause reads 0x8000_0007."),
        // Keyed by *capability*, like every region: the thing that interrupts is the console, and
        // `uart0` is the PLIC's name for that source rather than the table's name for the device.
        // Source 4 is from the FU540 device tree's `interrupts = <4>` and QEMU's
        // `SIFIVE_U_UART0_IRQ`, not from a guess; `via` settles the cause as machine external so
        // the table never writes 11 beside it.
        irq("console")
            .via(IrqSource::new(4))
            .doc("UART0 interrupt: PLIC source 4, arriving as mcause 11 (machine external)."),
    ];

    const CLOCKS: &'static [&'static Clock<'static>] = &[&domains::hifive::Core::CLOCK];

    // SiFive's own UART, which needs a fifo-full poll and an enable before it will transmit, and
    // the CLINT, whose counter is 16 KiB away from its compare.
    type Console = hal::FifoConsole<'static>;
    type Timer = hal::ClintTimer<'static>;
    // The same UART, other direction: one device, two windows onto one region.
    type Input = hal::UartInput<'static>;
}

/// QEMU's `virt` machine: the third board, and the first that is **not hardware**.
///
/// It exists because the OS's test image kept its own addresses in a file of constants, and that
/// is exactly where the wrong timer part got picked — `TimerPort` in place of the CLINT, one
/// screen away from a comment saying the counter lives at 0xbff8. A machine in the table puts the
/// address, the size and the part in one place, and the image reads them instead of restating
/// them.
///
/// The devices are QEMU's, not a vendor's: an NS16550A at 0x1000_0000 and a CLINT — the same
/// aclint the FU540 has, counter at 0xbff8 — at 0x0200_0000, in 32 KiB.
pub struct QemuVirt;

impl QemuVirt {
    const fn init(t: &mut cap::Table) {
        Uart::init::<cap::At<0x1000_0000, 256>>(t, Rights::new(true, true, false));
        // 48 KiB, not 32: the CLINT's software-interrupt block is the first 16 KiB and its timer
        // block the next 32, and `mtime` is the *last* word of the timer block — offset 0xbff8 from
        // the base. A window that stopped at 32 KiB covered `mtimecmp` and missed the counter, and
        // `ClintTimer::BYTES` is what said so, on the first read.
        Clint::init::<cap::At<0x0200_0000, { 48 * KiB }>>(t, Rights::new(true, true, false));
        // QEMU's `virt` models a PLIC at 0x0c00_0000, 6 MiB — the same block the FU540 has, so the
        // same driver reads both.
        Plic::init::<cap::At<0x0c00_0000, { 6 * MiB }>>(t, Rights::new(true, true, false));
    }
}

impl Machine for QemuVirt {
    type Shape = Riscv<32, 32>;

    /// RV32IMAC: what `riscv32imac-unknown-none-elf` compiles for, and what QEMU executes. The
    /// `A` is the reason this board can hold a lock the Pocket cannot.
    const ISA: Option<Isa> = Some(
        Isa::rv32()
            .with(Ext::M)
            .with(Ext::A)
            .with(Ext::C)
            .zicsr(),
    );
    const TARGET: Option<&'static str> = Some("riscv32imac-unknown-none-elf");
}

impl Board for QemuVirt {
    const NAME: &'static str = "virt";

    const DOC: &'static str =
        "QEMU's `virt` machine: a 16550, a CLINT, and 128 MiB of RAM. Not hardware — the third \
         board exists so the OS's test image reads its addresses and its parts from the table \
         instead of from a file of constants.";

    const TABLE: cap::Table = {
        let mut t = cap::Table::new();
        Self::init(&mut t);
        t.finish()
    };

    const REGIONS: &'static [Region] = Self::TABLE.regions();

    const IRQS: &'static [Irq] = &[irq("timer")
        .cause(Cause::MACHINE_TIMER)
        .doc("Machine timer interrupt from the CLINT; mcause reads 0x8000_0007.")];

    const CLOCKS: &'static [&'static Clock<'static>] = &[&domains::virt::Core::CLOCK];

    /// A real 16550: one byte per store, no fifo flag to poll, no enable.
    type Console = hal::ByteConsole<'static>;
    /// An aclint, exactly as on the FU540 — so the *same* part, at a different address.
    type Timer = hal::ClintTimer<'static>;
    /// The 16550's receive register at 0x00 and its line status at 0x05 — so this machine has a
    /// real keyboard, and the third board is the one that can be *used*.
    type Input = hal::Ns16550Input<'static>;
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
    /// The second machine's console is the FU540's UART, and its offsets are the manual's.
    ///
    /// `rxctrl` at 0x0c is the case that matters: the attribute parser used to find a literal's
    /// type suffix by trimming trailing letters, and `0x0c` ends in one, so it read 0 — a register
    /// silently aliased onto `txdata`, caught only because two registers may not share an offset.
    #[test]
    fn the_second_console_has_the_manual_s_offsets() {
        let console = crate::Hifive::REGIONS
            .iter()
            .find(|r| r.name().starts_with("console"))
            .expect("the HiFive has a console");
        let offsets: Vec<(&str, u32)> = console
            .registers
            .iter()
            .map(|r| (r.name, r.offset))
            .collect();
        assert_eq!(
            offsets,
            [
                ("txdata", 0x00),
                ("rxdata", 0x04),
                ("txctrl", 0x08),
                ("rxctrl", 0x0c),
                ("ie", 0x10),
                ("ip", 0x14),
                ("div", 0x18),
            ]
        );
    }

    /// And its timer is the CLINT: the compare at 0x4000, the shared counter at 0xbff8.
    #[test]
    fn the_second_timer_has_the_clint_s_offsets() {
        let timer = crate::Hifive::REGIONS
            .iter()
            .find(|r| r.name().starts_with("timer"))
            .expect("the HiFive has a timer");
        let offsets: Vec<(&str, u32)> = timer
            .registers
            .iter()
            .map(|r| (r.name, r.offset))
            .collect();
        assert_eq!(
            offsets,
            [("msip0", 0x0000), ("mtimecmp0", 0x4000), ("mtime", 0xbff8)]
        );
    }

    /// The row, against the board's published device tree.
    ///
    /// `fu540-c000.dtsi` is SiFive's own description of the SoC and `hifive-unleashed-a00.dts` the
    /// board's; both are in the Linux tree because both are the tables Linux boots from. Nothing
    /// else in the gate can check a source number: an address can be corroborated by a map, but "the
    /// UART is source 10" is a claim only the part's own table can settle.
    ///
    /// The two facts the DTSI states larger than the row does are stated as such, with the reason in
    /// the row: the board has 8 GiB and a `Region`'s size is a `u32`.
    #[test]
    fn the_row_is_the_boards_published_device_tree() {
        use crate::dts::{self, Dts};

        let spec = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("spec/fu540");
        let (Ok(soc), Ok(board)) = (
            std::fs::read_to_string(spec.join("fu540-c000.dtsi")),
            std::fs::read_to_string(spec.join("hifive-unleashed-a00.dts")),
        ) else {
            // Not fetched: `riscv/soc/spec/dt.sh` downloads them, and the crate tests do not require
            // the download. The gate's own run has them, which is where this fails when a row drifts.
            return;
        };

        // What the row says, by capability key: the region a name asks for.
        let row = |key: &str| {
            let region = crate::Hifive::REGIONS
                .iter()
                .find(|r| r.capability.key == key)
                .unwrap_or_else(|| panic!("the HiFive row has no {key}"));
            (region.base.get(), region.size as u64)
        };

        let dts = Dts::new(&soc);
        // The parent declares two cells of address and two of size, which is what `reg` is split by.
        assert_eq!(dts.cells_declared("#address-cells"), Some(2));
        assert_eq!(dts.cells_declared("#size-cells"), Some(2));

        // The controller: the row's base is the DTSI's, and its window is the whole block.
        let plic = dts.find("sifive,fu540-c000-plic").expect("the DTSI has a PLIC");
        assert_eq!(dts::reg(plic, 2, 2), Some(row("plic")), "the PLIC's address and window");

        // The console: the address, the window, and the source number no address can check.
        let uart = dts.find("sifive,fu540-c000-uart").expect("the DTSI has UART0");
        assert_eq!(dts::reg(uart, 2, 2), Some(row("console")), "UART0 address and window");
        let source = dts::cells(uart, "interrupts").expect("UART0 declares its source");
        assert_eq!(
            source.first().copied(),
            Some(u64::from(source_of::<crate::Hifive>("console").get())),
            "the row's `console` source is the DTSI's `interrupts`"
        );

        // The board's memory is in the board's file: `reg = <0x0 0x80000000 0x2 0x00000000>`, which
        // is 8 GiB — `0x2` in the high half of the size, and the one fact the row cannot state.
        let memory = Dts::new(&board).find("memory").expect("the board file describes its memory");
        let (base, size) = dts::reg(memory, 2, 2).expect("memory's reg is two cells of each");
        let (row_base, row_size) = row("memory");
        assert_eq!(row_base, base, "the DDR starts where the board file says");
        assert_eq!(size, 8 * GiB as u64, "the board file says 8 GiB");
        assert!(row_size <= size, "the row's window is inside it: {row_size:#x} > {size:#x}");
    }

    /// The source number is written once, in the row, and a caller names the interrupt instead —
    /// so a kernel cannot carry another board's number across.
    #[test]
    fn a_source_is_read_from_the_row_by_name() {
        assert_eq!(source_of::<crate::Hifive>("console").get(), 4);
    }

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

    impl Machine for Wide {
        type Shape = Riscv<64, 56>;

        // A fixture, not a board: it has a shape and nothing to say about an ISA.
        const ISA: Option<Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Wide {
        const NAME: &'static str = "wide";
        const DOC: &'static str = "";

        const TABLE: cap::Table = cap::Table::new();
        const REGIONS: &'static [Region] = Self::TABLE.regions();
        const IRQS: &'static [Irq] = &[];
        const CLOCKS: &'static [&'static Clock<'static>] = &[];
        // Synthetic: no hardware, so it borrows the Pocket's parts and cannot be wrong about them.
        type Console = hal::ByteConsole<'static>;
        type Timer = hal::TimerPort<'static>;
        type Input = hal::NoInput;
    }

    #[test]
    fn the_derived_numbers_follow_the_types() {
        assert_eq!(Pocket::XLEN, 32);
        assert_eq!(Pocket::SHAMT, 5);
        assert_eq!(Pocket::SHAMT_MASK, 0x1f);
        assert_eq!(Pocket::LANES, 4);
        assert_eq!(Pocket::DATA_ALIGN, 2);
        assert_eq!(Pocket::FETCH, 4);
        assert_eq!(Pocket::FETCH_ALIGN, 2);
        assert_eq!(Pocket::ADDR_SPACE, 1 << 32);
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
        assert!(Hifive::ADDR_SPACE > Pocket::ADDR_SPACE);
        for r in Hifive::REGIONS {
            assert!(
                r.base.get() + r.size as u64 <= Hifive::ADDR_SPACE,
                "{} escapes the address space",
                r.capability.key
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
        assert_eq!(bus_bits(32), bus_bits(Pocket::BUS));
        assert_eq!(bus_bits(64), bus_bits(32) + 32);
    }

    /// The bus's width is written twice — once as `Machine::BUS`, once as the width of every
    /// region's ports — and this is the join. A port wider than the declared bus would need
    /// hardware the machine does not have, and the duplicate would have hidden it.
    #[test]
    fn the_declared_bus_is_the_widest_port() {
        assert_eq!(
            Pocket::BUS,
            declared_bus_width::<Pocket>(),
            "Machine::BUS disagrees with the ports the regions declare"
        );
        assert!(
            declared_ports::<Pocket>() > 0,
            "no region declares a port, so the table says nothing about how it is touched"
        );
    }

    /// The latencies are **not** all the same, and that is the fact a core has to handle rather
    /// than assume. The console answers in the cycle it is asked; the RAMs register their read and
    /// answer the next. A core that assumed either value hung the machine on the other.
    #[test]
    fn the_ports_declare_two_different_latencies() {
        let (low, high) = declared_latencies::<Pocket>();
        assert!(
            low <= high,
            "the latency range is inverted: {low}..{high}"
        );
        assert!(
            high > low,
            "every port answers in {low} cycles — if that is now true, a core may assume it"
        );
    }

    /// The declaration is what the silicon does, not what the table can describe: the core traps
    /// M and every atomic, so the machine must not claim either. `soc targets` makes this same
    /// claim against the compiler; here it is made against the machine.
    #[test]
    fn the_pocket_implements_what_the_core_retires() {
        let isa = Pocket::ISA.expect("the Pocket is a RISC-V core");
        assert_eq!(isa.width(), 32);
        assert!(isa.has(Ext::Zicsr), "the trap model is built on the CSRs");
        for ext in [Ext::M, Ext::A, Ext::C, Ext::F, Ext::D, Ext::V] {
            assert!(!isa.has(ext), "the core traps {}", ext.as_str());
        }
    }

    #[test]
    fn an_extension_is_a_bit_and_the_set_grows() {
        let base = Isa::rv32();
        let some = base.with(Ext::M).with(Ext::A);
        assert!(!base.has(Ext::M));
        assert!(some.has(Ext::M) && some.has(Ext::A) && !some.has(Ext::C));
        assert_eq!(some.width(), 32, "adding an extension does not change the width");
        assert_ne!(base, some);
    }

    /// Each machine answers for itself, and `None` is an answer: the 6502 is not a RISC-V core
    /// and rustc has no target for it.
    #[test]
    fn the_sketch_machines_declare_their_own() {
        assert!(Hifive::ISA.expect("RV64GC").has(Ext::M));
        assert_eq!(Hifive::TARGET, Some("riscv64gc-unknown-none-elf"));
        assert_eq!(Mos::ISA, None);
        assert_eq!(Mos::TARGET, None);
        assert_eq!(Pocket::TARGET, Some("riscv32i-unknown-none-elf"));
    }

    /// The width is said twice — the shape the machine is cast at, and the ISA it declares — so
    /// the two must agree. A 64-bit ISA on a 32-bit shape would satisfy every other check.
    #[test]
    fn the_declared_isa_is_the_shape_it_is_cast_at() {
        for (name, width, isa) in [
            ("pocket", Pocket::XLEN, Pocket::ISA),
            ("hifive", Hifive::XLEN, Hifive::ISA),
        ] {
            if let Some(isa) = isa {
                assert_eq!(u32::from(isa.width()), width, "{name}");
            }
        }
    }

    /// The prose is a view of the declaration: `docs/generated/CPU.md` said M for a core that traps it, and
    /// the manual now renders this instead of retyping it.
    #[test]
    fn the_claim_is_spelled_the_way_a_manual_spells_it() {
        assert_eq!(Isa::rv32().zicsr().claim(), "rv32i + zicsr");
        assert_eq!(
            Hifive::ISA.expect("RV64GC").claim(),
            "rv64imafdc + zicsr + zifencei"
        );
    }

    /// A port is a token on an `input` line: `input wire clk_74a,`, however the columns are padded.
    fn declares_port(top: &str, pin: &str) -> bool {
        top.lines().any(|line| {
            let decl = line.trim_start();
            decl.starts_with("input")
                && decl
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|token| token == pin)
        })
    }

    /// A ball is one ball: `set_location_assignment PIN_V15 -to clk_74a`, however the project file
    /// spells its whitespace.
    fn ball_of(qsf: &str, pin: &str) -> Option<String> {
        qsf.lines().find_map(|line| {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            match tokens.as_slice() {
                ["set_location_assignment", ball, "-to", to] if *to == pin => {
                    ball.strip_prefix("PIN_").map(str::to_string)
                }
                _ => None,
            }
        })
    }

    /// A clock has to name something the carrier has. A pin that is not a port is a fact nothing
    /// can constrain, and a PLL output that is not in the top is a promise the fitter cannot keep.
    /// The period the vendor SDC states is then checked against the rate the table declares, so a
    /// toolchain file is a second copy only until the build disagrees with it.
    ///
    /// And a pin names its ball, which is the one fact in the table a *placer* can use: the
    /// project file already states where every pad goes, and this is where the table says the
    /// table is right rather than a second opinion.
    #[test]
    fn every_clock_names_a_net_the_carrier_has() {
        use std::path::Path;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let top = std::fs::read_to_string(root.join("board/pocket/src/fpga/core/core_top.v"))
            .expect("the carrier's top");
        let sdc = std::fs::read_to_string(
            root.join("board/pocket/src/fpga/apf/apf_constraints.sdc"),
        )
        .expect("the carrier's constraints");
        let qsf = std::fs::read_to_string(root.join("board/pocket/src/fpga/ap_core.qsf"))
            .expect("the fitter's project");
        for clock in Pocket::CLOCKS {
            match clock.source {
                Source::Pin { pin, ball, hz } => {
                    assert!(
                        declares_port(&top, pin),
                        "{} names `{pin}`, which is not a port of core_top",
                        clock.name
                    );
                    let ball = ball.unwrap_or_else(|| {
                        panic!("{}: a pin on this board is on a ball, and `{pin}` names none", clock.name)
                    });
                    assert_eq!(
                        ball_of(&qsf, pin).as_deref(),
                        Some(ball),
                        "{}: the table puts `{pin}` on {ball}, the project elsewhere",
                        clock.name
                    );
                    let line = sdc
                        .lines()
                        .find(|line| line.contains(&format!("[get_ports {pin}]")))
                        .unwrap_or_else(|| {
                            panic!("{}: the SDC has no create_clock for {pin}", clock.name)
                        });
                    let period: f64 = line
                        .split("-period ")
                        .nth(1)
                        .and_then(|rest| rest.split_whitespace().next())
                        .and_then(|period| period.parse().ok())
                        .unwrap_or_else(|| panic!("{}: no period for {pin}", clock.name));
                    let table = 1e9 / hz as f64;
                    assert!(
                        (period - table).abs() < 0.001,
                        "{}: the SDC says {period} ns, the table says {table:.6}",
                        clock.name
                    );
                }
                Source::Pll { .. } => {}
                Source::PllOutput {
                    instance, output, ..
                } => {
                    assert!(top.contains(instance), "{} names `{instance}`", clock.name);
                    assert!(top.contains(output), "{} names `{output}`", clock.name);
                }
            }
        }
    }

    /// `12.287999 MHz` -> 12287999.0. The wizard states whole hertz at six decimals of a MHz.
    fn megahertz(value: &str) -> f64 {
        value
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|mhz| mhz * 1e6)
            .unwrap_or_else(|| panic!("`{value}` is not a frequency"))
    }

    /// A PLL output's rate is the wizard's, not this table's opinion of it.
    ///
    /// `altera_pll` states 12.287999 MHz for `outclk_0` and the carrier's top names the net it
    /// drives; the table declares 12.288 MHz on that net. Neither number derives from the other —
    /// the ratio is fractional, which is why the table could not compute it — so the check is the
    /// two files agreeing, which is what the open issue said nothing did. And the PLL's reference
    /// is the pin the tree already names, at the rate the tree gives that pin.
    #[test]
    fn a_pll_output_is_the_rate_the_wizard_made() {
        use std::path::Path;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let facts = crate::facts::Facts::collect(&root);
        for clock in Pocket::CLOCKS {
            let Source::PllOutput {
                instance,
                output,
                hz,
            } = clock.source
            else {
                continue;
            };
            let pll = format!("board/pocket/src/fpga/core/{instance}/{instance}_0002.v");
            let made = facts
                .clocks(&pll, "board/pocket/src/fpga/core/core_top.v")
                .unwrap_or_else(|| panic!("{}: {pll} is not a PLL this table can read", clock.name));
            let root_hz = Pocket::CLOCKS
                .iter()
                .find_map(|c| match c.source {
                    Source::Pin { pin, hz, .. } if pin == made.reference => Some(hz),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the PLL's reference `{}` is not a clock in the table",
                        clock.name, made.reference
                    )
                });
            let fed = megahertz(&made.reference_mhz);
            assert!(
                (fed - root_hz as f64).abs() < 2.0,
                "{}: the wizard is fed {}, the table says the pin is {root_hz} Hz",
                clock.name,
                made.reference_mhz
            );
            let out = made
                .outputs
                .iter()
                .find(|out| out.net == output)
                .unwrap_or_else(|| panic!("{}: no PLL output drives `{output}`", clock.name));
            let wizard = megahertz(&out.mhz);
            assert!(
                (wizard - hz as f64).abs() < 2.0,
                "{}: the wizard sets {} on {}, the table declares {hz} Hz",
                clock.name,
                out.mhz,
                out.port
            );
        }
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
/// It is a `Board`, so every view renders it, and the numbers it derives are the evidence:
/// `XLEN` 8, `LANES` 1, `SHAMT` 3, `ADDR_SPACE` 64 KiB.
pub struct Mos;

impl Mos {
    const fn init(t: &mut cap::Table) {
        Memory::init::<cap::At<0x0000, { 2 * KiB }>>(t, Rights::new(true, true, false));
        Memory::init::<cap::At<0xe000, { 8 * KiB }>>(t, Rights::new(true, false, true));
    }
}

impl Machine for Mos {
    type Shape = Riscv<8, 16>;

    /// Not a RISC-V core: there is no ISA to declare, and no rustc target that could build for it.
    /// `None` is the honest answer, and `soc targets` says so rather than inventing one.
    const ISA: Option<Isa> = None;
    const TARGET: Option<&'static str> = None;

    /// The opcode is one byte, so a fetch is one byte and the fetch alignment is trivial.
    const INSTR: u32 = 8;
    /// One byte per transfer: this machine has no bus wider than its word.
    const BUS: u32 = 8;
    /// A 6502 page is 256 bytes, which is what the stack and the zero page are indexed by.
    const PAGE: u32 = 256;
    /// There is no counter in this description; the number is still the machine's to state.
    const COUNTER: u32 = 0;
}

impl Board for Mos {
    const NAME: &'static str = "mos";

    const DOC: &'static str =
        "A 6502-shaped machine: an eight-bit word, a sixteen-bit address, and an opcode one \
         byte wide. Not our silicon; the scale is the point.";

    const TABLE: cap::Table = {
        let mut t = cap::Table::new();
        Self::init(&mut t);
        t.finish()
    };

    const REGIONS: &'static [Region] = Self::TABLE.regions();

    const IRQS: &'static [Irq] = &[];

    const CLOCKS: &'static [&'static Clock<'static>] = &[&domains::mos::Core::CLOCK];

    // A machine with no hardware yet: it inherits the Pocket's parts, because a part it does not
    // have is a part it cannot be wrong about. The day it has a board, these lines are the whole of
    // what changes here.
    type Console = hal::ByteConsole<'static>;
    type Timer = hal::TimerPort<'static>;
    type Input = hal::NoInput;
}
// endregion: a-machine-that-is-not-this-one
