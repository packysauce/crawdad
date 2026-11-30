//! The machine, in one place — and in one language.
//!
//! A machine is a *type*, not a value: it implements [`Machine`] with four associated
//! consts and is never instantiated. That is what makes it a compile-time object, and it
//! is the shape a `#[derive(Machine)]` would generate later, so today's `impl` and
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

/// The machine addresses 4 GiB; a region may end exactly at the top.
pub const ADDR_SPACE: u64 = 1 << 32;

/// A machine: everything the layers above need to know about the hardware, as consts.
pub trait Machine {
    const NAME: &'static str;
    const DOC: &'static str;
    /// The units of bus decode, in the order the docs and the decode present them.
    const REGIONS: &'static [Region];
    const IRQS: &'static [Irq];
}

/// A region is the unit of bus decode: one region, one chip select, one comparison.
/// Sizes are powers of two and bases are aligned to them, so the decode is a pair of
/// comparisons and an offset is a subtraction.
#[derive(Clone, Copy)]
pub struct Region {
    pub name: &'static str,
    pub base: u32,
    pub size: u32,
    pub kind: Kind,
    pub doc: &'static str,
    pub registers: &'static [Register],
}

impl Region {
    const EMPTY: Region = Region {
        name: "",
        base: 0,
        size: 0,
        kind: Kind::Ram,
        doc: "",
        registers: &[],
    };

    pub const fn at(mut self, base: u32) -> Self {
        self.base = base;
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

    /// Last address inside the region.
    pub const fn end(&self) -> u32 {
        // `base + size` may be exactly 2^32, so subtract first.
        self.base + (self.size - 1)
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
pub struct Pocket;

impl Machine for Pocket {
    const NAME: &'static str = "pocket";

    const DOC: &'static str =
        "A 32-bit RISC-V machine on a Cyclone V. One address space, a handful of devices, \
         no memory management: the kernel is trusted and so is everything it runs.";

    const REGIONS: &'static [Region] = &[
        region("bram")
            .at(0x0000_0000)
            .size(16 * KiB)
            .kind(Kind::Ram)
            .doc("16 KiB of block RAM. Reset vector, stacks, and the first programs."),
        region("console")
            .at(0x8000_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc(
                "Write a byte, the testbench prints it. The only output device until the \
                 framebuffer console exists.",
            ),
        region("timer")
            .at(0x8004_0000)
            .size(4 * KiB)
            .kind(Kind::Mmio)
            .doc("CLINT-shaped 64-bit counter and compare register.")
            .registers(&[
                register("mtime")
                    .at(0x0)
                    .width(64)
                    .access(Access::Rw)
                    .doc("Free-running counter, incremented every clock."),
                register("mtimecmp")
                    .at(0x8)
                    .width(64)
                    .access(Access::Rw)
                    .doc("The timer interrupts when mtime >= mtimecmp."),
            ]),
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
        .doc("Machine timer interrupt; mcause reads 0x8000_0007.")];
}

// A machine that cannot exist does not compile. The const evaluator cannot format, so the
// build reports only this message — `cargo test --lib` runs with this assertion
// switched off and names the offending region instead.
#[cfg(not(test))]
const _: () = assert!(
    crate::validate::check(Pocket::REGIONS, Pocket::IRQS).is_ok(),
    "riscv/machine/src/spec.rs: the machine table is invalid (cargo test --lib says why)"
);
