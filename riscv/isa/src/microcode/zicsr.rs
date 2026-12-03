use super::*;

// One verb, six instructions: the source is a register in three of them and a five-bit field in
// the other three, and what it does to the CSR is the only thing that differs.

impl Instruction for Csrrw {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, core.reg(self.rs1), CsrHow::Replace)
    }
}

impl Instruction for Csrrs {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, core.reg(self.rs1), CsrHow::Set)
    }
}

impl Instruction for Csrrc {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, core.reg(self.rs1), CsrHow::Clear)
    }
}

impl Instruction for Csrrwi {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, self.zimm as Word, CsrHow::Replace)
    }
}

impl Instruction for Csrrsi {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, self.zimm as Word, CsrHow::Set)
    }
}

impl Instruction for Csrrci {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.csr_update(self.rd, self.csr, self.zimm as Word, CsrHow::Clear)
    }
}
