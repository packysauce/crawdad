//! The value operations, once.
//!
//! Twenty-seven instructions share one body because they share one algebra and differ only in
//! where the second operand comes from — a register, a sign-extended immediate, a shift amount —
//! and in which operator they are. Both of those are carried by the struct, so the operands are
//! type parameters and the arithmetic is the one written over `word::Word`.

use super::*;

impl<A: Operand, B: Operand> Instruction for AluOp<A, B> {
    fn exec<M: Bus>(self, core: &mut Core<'_, M>, _: Addr) -> Outcome {
        core.put(self.rd, alu32(self.k, self.a.read(core), self.b.read(core)))
    }
}

impl<A: Operand, B: Operand> Instruction for MulOp<A, B> {
    fn exec<M: Bus>(self, core: &mut Core<'_, M>, _: Addr) -> Outcome {
        core.put(self.rd, mul32(self.k, self.a.read(core), self.b.read(core)))
    }
}
