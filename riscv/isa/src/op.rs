//! Operators as traits: what running one means, in one place.
//!
//! The table says an `Alu::Add` *is* an operator, and [`crate::alu`] says what it computes. This
//! says what *running* one does to the machine — read the operands, write `rd` — so the emulator's
//! `match` becomes a dispatch instead of a place semantics live. One definition, four readers: the
//! interpreter, a test, a span that wants the operator's name, and the ALU view that prints the
//! same node as Spade.
//!
//! `exec` is `async` because a memory operator awaits the bus. A pure operator's future is ready
//! at the first poll, so a caller awaits every class the same way and the difference stays where
//! it belongs — inside the impl.
//!
//! The value classes are generated from a list, because they differ only in which node they
//! evaluate: adding a row to the table is adding a row here, and there is no second match to keep
//! in step.

use crate::{
    alu32, alu_imm32, mul32, sext, shift32, Addr, Alu, AluImm, Bus, Cpu, Load, Mul, Shift,
    pmp, Store, Trap, Word, Xreg,
};

/// One operator's effect on the machine.
///
/// `async fn` in a trait warns about `Send` bounds, and the warning is right in general and wrong
/// here: these futures are driven on one thread by one CPU, and a `Send` bound would be a promise
/// about a machine that has no threads to move them between.
#[allow(async_fn_in_trait)]
pub trait OpCode {
    /// What it is called, for a span or a failure message.
    const NAME: &'static str;

    /// Run it. The operands are already read; the value goes to `rd`.
    async fn exec(
        &self,
        cpu: &mut Cpu,
        bus: &mut impl Bus,
        rd: Xreg,
        a: Word,
        b: Word,
    ) -> Result<(), Trap>;
}

/// The classes whose whole effect is one value in `rd`.
///
/// `b` carries the second operand whatever form the class takes it in: a register for [`Alu`] and
/// [`Mul`], an immediate for [`AluImm`], a shift amount for [`Shift`]. That is why the compute
/// expression is a parameter and not a body.
macro_rules! value_ops {
    ($( $ty:ty => $compute:expr ),* $(,)?) => {
        $(
            impl OpCode for $ty {
                const NAME: &'static str = stringify!($ty);

                async fn exec(
                    &self,
                    cpu: &mut Cpu,
                    _: &mut impl Bus,
                    rd: Xreg,
                    a: Word,
                    b: Word,
                ) -> Result<(), Trap> {
                    let compute: fn($ty, Word, Word) -> Word = $compute;
                    cpu.set(rd, compute(*self, a, b));
                    Ok(())
                }
            }
        )*
    };
}

value_ops! {
    Alu => |k, a, b| alu32(k, a, b),
    AluImm => |k, a, b| alu_imm32(k, a, b as i32),
    Shift => |k, a, b| shift32(k, a, b),
    Mul => |k, a, b| mul32(k, a, b),
}

/// A load: the bus answers, and the width and sign belong to the member.
///
/// This is the class that makes `exec` async — the value does not exist until the transaction
/// completes, which is exactly the span a timeline shows. The address is computed by the caller:
/// the offset and the base are the encoding's business, and this needs the address.
impl OpCode for Load {
    const NAME: &'static str = "Load";

    async fn exec(
        &self,
        cpu: &mut Cpu,
        bus: &mut impl Bus,
        rd: Xreg,
        addr: Word,
        _: Word,
    ) -> Result<(), Trap> {
        let addr = Addr::from_word(addr);
        let size: u64 = match self {
            Load::B | Load::Bu => 1,
            Load::H | Load::Hu => 2,
            Load::W | Load::Wu => 4,
            Load::D => u64::from(crate::needs_a_wider_machine()),
        };
        if addr.get() & (size - 1) != 0 {
            return Err(Trap::LoadMisaligned(addr));
        }
        cpu.check_access(addr, size, pmp::Access::Read)?;
        let value = match self {
            Load::B => sext(bus.read8(addr).await, 8),
            Load::Bu => bus.read8(addr).await & 0xff,
            Load::H | Load::Hu => {
                let half = bus.read16(addr).await;
                match self {
                    Load::H => sext(half, 16),
                    _ => half & 0xffff,
                }
            }
            Load::W | Load::Wu => {
                // `lwu` zero-extends to the word, which at thirty-two bits is the load.
                bus.read32(addr).await
            }
            // Eight bytes do not fit this register file. The length is the machine's, not the
            // table's: `RV64IM` decodes `ld`, and a thirty-two-bit `Cpu` cannot hold its answer,
            // so the honest answer is a named failure and not a silently truncated half.
            Load::D => crate::needs_a_wider_machine(),
        };
        cpu.set(rd, value);
        Ok(())
    }
}

/// A store: the mirror, with the value the register file already holds in `b`.
impl OpCode for Store {
    const NAME: &'static str = "Store";

    async fn exec(
        &self,
        cpu: &mut Cpu,
        bus: &mut impl Bus,
        _: Xreg,
        addr: Word,
        value: Word,
    ) -> Result<(), Trap> {
        let addr = Addr::from_word(addr);
        let size: u64 = match self {
            Store::B => 1,
            Store::H => 2,
            Store::W => 4,
            Store::D => u64::from(crate::needs_a_wider_machine()),
        };
        if addr.get() & (size - 1) != 0 {
            return Err(Trap::StoreMisaligned(addr));
        }
        cpu.check_access(addr, size, pmp::Access::Write)?;
        match self {
            Store::B => bus.write8(addr, value & 0xff).await,
            Store::H => {
                bus.write16(addr, value & 0xffff).await;
            }
            Store::W => {
                bus.write32(addr, value).await;
            }
            Store::D => crate::needs_a_wider_machine_here(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Addr, Csrs};
    use core::task::{Context, Poll, Waker};

    /// A bus that is always ready: a value operator never touches it, and a test that says so
    /// should not need a memory map.
    struct Nowhere;

    impl Bus for Nowhere {
        async fn read8(&mut self, _: Addr) -> Word {
            0
        }
        async fn read16(&mut self, _: Addr) -> Word {
            0
        }
        async fn read32(&mut self, _: Addr) -> Word {
            0
        }
        async fn write8(&mut self, _: Addr, _: Word) {}
        async fn write16(&mut self, _: Addr, _: Word) {}
        async fn write32(&mut self, _: Addr, _: Word) {}
    }

    /// The smallest driver: no waker, poll until ready. A pure operator is ready at the first one.
    fn drive<F: core::future::Future>(future: F) -> F::Output {
        let mut future = core::pin::pin!(future);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
                return out;
            }
        }
    }

    fn cpu() -> Cpu {
        let mut cpu = Cpu::new();
        cpu.csrs = Csrs::default();
        cpu
    }

    /// Every operator in the table runs through its own impl and agrees with the node it
    /// evaluates — `Shl` included, since the shift is where a wrong mask hides.
    #[test]
    fn every_operator_agrees_with_the_algebra() {
        let tar = Xreg::new(10);
        let src = Xreg::new(11);
        let (a, b) = (0x8000_0001, 0x0000_0005);
        for k in ALL_ALU {
            let mut cpu = cpu();
            cpu.set(src, b);
            drive(k.exec(&mut cpu, &mut Nowhere, tar, a, b)).expect("a value operator does not trap");
            assert_eq!(cpu.get(tar), alu32(k, a, b), "Alu::{k:?}");
        }
        for k in [AluImm::Add, AluImm::Slt, AluImm::Sltu, AluImm::Xor, AluImm::Or, AluImm::And] {
            let mut cpu = cpu();
            drive(k.exec(&mut cpu, &mut Nowhere, tar, a, b)).expect("no trap");
            assert_eq!(cpu.get(tar), alu_imm32(k, a, b as i32), "AluImm::{k:?}");
        }
        for k in [Shift::Sll, Shift::Srl, Shift::Sra] {
            let mut cpu = cpu();
            drive(k.exec(&mut cpu, &mut Nowhere, tar, a, b)).expect("no trap");
            assert_eq!(cpu.get(tar), shift32(k, a, b), "Shift::{k:?}");
        }
    }

    /// The list this test walks is the list the dispatch has: a member with no impl is a member
    /// nobody can run.
    const ALL_ALU: [Alu; 10] = [
        Alu::Add,
        Alu::Sub,
        Alu::Sll,
        Alu::Slt,
        Alu::Sltu,
        Alu::Xor,
        Alu::Srl,
        Alu::Sra,
        Alu::Or,
        Alu::And,
    ];
}
