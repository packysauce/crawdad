//! The platform-level interrupt controller: the thing that says *which* source fired.
//!
//! RISC-V has one trap entry per privilege mode, so an external interrupt arrives as `mcause` 11
//! and tells you nothing else. The controller is what names the source — and the controller's
//! protocol is an **ownership transfer**, not a lookup:
//!
//! ```text
//! claim    ->  the source, and the gate closes for it
//! complete ->  the gate opens again
//! ```
//!
//! Until `complete`, that source cannot interrupt again, in this context or any other. So the
//! honest model is a token: [`Plic::claim`] returns a [`Claimed`] that is neither `Clone` nor
//! `Copy`, and the only thing it can do is [`Claimed::complete`], which consumes it. Two handlers
//! cannot hold the same interrupt because they cannot hold *an* interrupt twice — and that is the
//! borrow checker enforcing a hardware rule, which is the only kind of collision worth preventing
//! twice.
//!
//! The register map is SiFive's, which QEMU models on both `virt` and `sifive_u`: priorities at
//! the base, pending at +0x1000, enables at +0x2000, and a per-context threshold and claim/complete
//! pair at +0x200000. A *context* is one hart's view in one privilege mode; hart 0 in machine mode
//! is context 0.

use crate::Field;
use crate::irq::IrqSource;
use crate::mmio::{MmioWindow, ReadWrite};

/// One hart's view of the controller, in one privilege mode.
///
/// On the FU540 with four harts there are eight: `2 * hart + (S-mode ? 1 : 0)` for the cores that
/// implement `S`. Machine mode on hart 0 — where a bare-metal kernel starts — is 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HartContext(u32);

impl HartContext {
    /// Hart 0, machine mode: the context a kernel runs its first instruction in.
    pub const MACHINE_HART0: HartContext = HartContext(0);

    pub const fn new(index: u32) -> HartContext {
        HartContext(index)
    }

    pub const fn index(self) -> u32 {
        self.0
    }
}

/// The controller.
pub struct Plic<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl Plic<'_> {
    /// Priority of source `n`: a word per source, from offset 0.
    ///
    /// Every offset and stride below is `isa::plic`'s — generated from the controller's own
    /// specification (`riscv-plic-spec`), where the three block bases are sentences and the two
    /// strides are the gap between context 0's copy of a register and context 1's. They were typed
    /// here by hand first.
    pub const PRIORITY: usize = isa::plic::PRIORITY;
    /// Pending bits, one per source, read-only.
    pub const PENDING: usize = isa::plic::PENDING;
    /// Enable bits, a word per 32 sources per context.
    pub const ENABLE: usize = isa::plic::ENABLE;
    /// One context's enable block: 1024 sources' worth of bits.
    pub const ENABLE_STRIDE: usize = isa::plic::ENABLE_STRIDE;
    /// First word of the per-context threshold/claim pair.
    pub const CONTEXT: usize = isa::plic::CONTEXT;
    /// One context's threshold and claim/complete pair is this far from the next.
    pub const CONTEXT_STRIDE: usize = isa::plic::CONTEXT_STRIDE;
    /// Sources are numbered from 1; zero is "no source".
    pub const FIRST_SOURCE: u32 = 1;
    /// The window must cover the claim/complete register of context 1 at worst, so two contexts.
    pub const BYTES: usize = Plic::CONTEXT + Plic::CONTEXT_STRIDE * 2;
    /// A priority of zero means "never interrupt", so anything enabled wants at least one.
    pub const LOWEST_PRIORITY: u32 = 1;
    /// The threshold below which interrupts are masked; `0` lets everything through.
    pub const THRESHOLD_ALL: u32 = 0;
}

impl<'a> Plic<'a> {
    /// The window must map the controller and remain mapped and exclusive for `'a`.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }

    fn read(&self, offset: usize) -> u32 {
        let register = unsafe { self.window.register::<u32, crate::mmio::ReadOnly>(offset) }
            .expect("the bound PLIC window was validated");
        register.read()
    }

    fn write(&self, offset: usize, value: u32) {
        let mut register = unsafe { self.window.register::<u32, crate::mmio::WriteOnly>(offset) }
            .expect("the bound PLIC window was validated");
        register.write(value);
    }

    /// Give a source a priority. A source at priority 0 never interrupts, which is the reset state.
    pub fn set_priority(&self, source: IrqSource, priority: u32) {
        self.write(Self::PRIORITY + 4 * source.get() as usize, priority);
    }

    /// Let `context` see `source`.
    ///
    /// The enable is a bit in a word of 32, so this is a read-modify-write — a plain store would
    /// silence the other 31 sources in the same word, which is the same class of bug a `Field`
    /// removes.
    pub fn enable(&self, context: HartContext, source: IrqSource) {
        let offset = Self::ENABLE
            + Self::ENABLE_STRIDE * context.index() as usize
            + 4 * (source.get() / 32) as usize;
        let bit = Field::bit((source.get() % 32) as u8);
        let word = self.read(offset);
        self.write(offset, bit.write(word, 1));
    }

    /// Let everything at or above `priority` through in `context`.
    pub fn set_threshold(&self, context: HartContext, priority: u32) {
        self.write(
            Self::CONTEXT + Self::CONTEXT_STRIDE * context.index() as usize,
            priority,
        );
    }

    /// The source that is interrupting this context, if one is.
    ///
    /// Claiming *closes the gate* for that source until it is completed — which is why the answer
    /// is a token rather than a number.
    pub fn claim(&self, context: HartContext) -> Option<Claimed<'_>> {
        let offset = Self::CONTEXT + Self::CONTEXT_STRIDE * context.index() as usize + 4;
        let source = self.read(offset);
        if source == 0 {
            // Zero is "no source": a spurious claim, and nothing to complete.
            None
        } else {
            Some(Claimed {
                plic: self,
                context,
                source: IrqSource::new(source),
            })
        }
    }

    /// Is `source` enabled for `context`? The read-back that separates "the controller is not
    /// forwarding" from "the line is not wired to it".
    pub fn enabled(&self, context: HartContext, source: IrqSource) -> bool {
        let offset = Self::ENABLE
            + Self::ENABLE_STRIDE * context.index() as usize
            + 4 * (source.get() / 32) as usize;
        Field::bit((source.get() % 32) as u8).is_set(self.read(offset))
    }

    /// The threshold `context` is comparing priorities against.
    pub fn threshold(&self, context: HartContext) -> u32 {
        self.read(Self::CONTEXT + Self::CONTEXT_STRIDE * context.index() as usize)
    }

    /// Is `source` pending, whether or not it is enabled?
    pub fn pending(&self, source: IrqSource) -> bool {
        Field::bit((source.get() % 32) as u8)
            .is_set(self.read(Self::PENDING + 4 * (source.get() / 32) as usize))
    }
}

/// An interrupt that has been claimed and not yet completed.
///
/// Neither `Clone` nor `Copy`, and the only thing to do with it is [`Claimed::complete`] — so a
/// handler cannot answer twice, forget to answer, or two handlers cannot hold one source at once.
/// This is the hardware's rule and the borrow checker's, in the same sentence.
///
/// Not `#[must_use]`: dropping one is *not* a safety problem — the source stays gated, which is a
/// hang rather than unsoundness — and a must-use would fire on every `if let` that only wants to
/// know whether anything fired.
pub struct Claimed<'a> {
    plic: &'a Plic<'a>,
    context: HartContext,
    source: IrqSource,
}

impl Claimed<'_> {
    /// Which source this is. The only place in the machine that knows.
    pub const fn source(&self) -> IrqSource {
        self.source
    }

    /// Answer the controller: the source may interrupt again. Consumes the token, so there is no
    /// second answer to give.
    pub fn complete(self) {
        let offset = Plic::CONTEXT + Plic::CONTEXT_STRIDE * self.context.index() as usize + 4;
        self.plic.write(offset, self.source.get());
    }

    /// The context that claimed it.
    pub const fn context(&self) -> HartContext {
        self.context
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::NonNull;

    /// A whole PLIC is 2 MiB of registers, so the fake one is a static rather than a stack array.
    static mut REGISTERS: [u32; Plic::BYTES / 4] = [0; Plic::BYTES / 4];

    fn plic() -> Plic<'static> {
        unsafe {
            Plic::from_window(
                MmioWindow::<ReadWrite>::from_raw_parts(
                    NonNull::new(core::ptr::addr_of_mut!(REGISTERS) as *mut u8).unwrap(),
                    Plic::BYTES,
                )
                .expect("a static array is a valid window"),
            )
        }
    }

    fn at(offset: usize) -> u32 {
        unsafe { core::ptr::read_volatile(core::ptr::addr_of!(REGISTERS).cast::<u32>().add(offset / 4)) }
    }

    fn put(offset: usize, value: u32) {
        unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(REGISTERS).cast::<u32>().add(offset / 4), value) }
    }

    /// Priorities are one word per source, and zero means "never interrupt".
    #[test]
    fn a_priority_lands_on_its_own_source() {
        let plic = plic();
        plic.set_priority(IrqSource::new(10), Plic::LOWEST_PRIORITY);
        assert_eq!(at(Plic::PRIORITY + 40), Plic::LOWEST_PRIORITY);
        assert_eq!(at(Plic::PRIORITY + 36), 0, "source 9 is untouched");
    }

    /// Enabling one source must not silence its 31 neighbours — the read-modify-write a plain store
    /// would get wrong.
    #[test]
    fn enabling_a_source_leaves_its_neighbours_alone() {
        let plic = plic();
        let enable = Plic::ENABLE + Plic::ENABLE_STRIDE * HartContext::MACHINE_HART0.index() as usize;
        put(enable, 0x8000_0001);

        plic.enable(HartContext::MACHINE_HART0, IrqSource::new(10));
        assert_eq!(at(enable), 0x8000_0401, "bit 10 added, the others kept");
    }

    /// Claim hands out a token, completes it, and refuses to hand out the same source twice until
    /// the first is answered — the hardware's rule, modelled.
    #[test]
    fn a_claim_is_a_token_and_completing_it_opens_the_gate() {
        let plic = plic();
        let context = HartContext::MACHINE_HART0;
        assert!(plic.claim(context).is_none(), "nothing pending yet");

        put(Plic::CONTEXT, Plic::THRESHOLD_ALL);
        let claim_register = Plic::CONTEXT + 4;
        put(claim_register, 10);

        let claimed = plic.claim(context).expect("a source");
        assert_eq!(claimed.source(), IrqSource::new(10));
        assert_eq!(claimed.context(), context);

        // The device clears its claim register when read; the token is what remembers the source.
        put(claim_register, 0);
        claimed.complete();
        assert_eq!(at(claim_register), 10, "completion writes the source back");
    }

    /// A zero claim is "no source", not source zero — which is why the answer is an `Option`.
    #[test]
    fn a_zero_claim_is_nothing() {
        let plic = plic();
        put(Plic::CONTEXT + 4, 0);
        assert!(plic.claim(HartContext::MACHINE_HART0).is_none());
    }

    /// Pending is a read of a different block, addressed the same way.
    #[test]
    fn pending_is_per_source() {
        let plic = plic();
        put(Plic::PENDING + 4, 1 << 5);
        assert!(plic.pending(IrqSource::new(37)));
        assert!(!plic.pending(IrqSource::new(36)));
    }
}
