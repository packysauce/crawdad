use super::*;

impl Instruction for Lui {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.put(self.rd, self.imm.0)
    }
}

impl Instruction for Auipc {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.put(self.rd, core.pc().add(self.imm.0).word())
    }
}

impl Instruction for Jal {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let to = core.pc().add(self.target.0 as Word);
        core.link(self.rd, next, to)
    }
}

impl Instruction for Jalr {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        // The target first: `jalr rd, rd, 0` links over the register it just read.
        let to = Addr::from_word(core.reg(self.rs1).wrapping_add(self.imm.0 as Word)).align_down(2);
        core.link(self.rd, next, to)
    }
}

impl Instruction for Beq {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump(core.reg(self.rs1) == core.reg(self.rs2), self.target)
    }
}

impl Instruction for Bne {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump(core.reg(self.rs1) != core.reg(self.rs2), self.target)
    }
}

impl Instruction for Blt {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump((core.reg(self.rs1) as i32) < (core.reg(self.rs2) as i32), self.target)
    }
}

impl Instruction for Bge {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump((core.reg(self.rs1) as i32) >= (core.reg(self.rs2) as i32), self.target)
    }
}

impl Instruction for Bltu {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump(core.reg(self.rs1) < core.reg(self.rs2), self.target)
    }
}

impl Instruction for Bgeu {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        core.jump(core.reg(self.rs1) >= core.reg(self.rs2), self.target)
    }
}

impl Instruction for Lb {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let byte = core.byte(at)?;
        core.put(self.rd, sext(byte, 8))
    }
}

impl Instruction for Lh {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let half = core.half(at)?;
        core.put(self.rd, sext(half, 16))
    }
}

impl Instruction for Lw {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let word = core.word(at)?;
        core.put(self.rd, word)
    }
}

impl Instruction for Lbu {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let byte = core.byte(at)?;
        core.put(self.rd, byte)
    }
}

impl Instruction for Lhu {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let half = core.half(at)?;
        core.put(self.rd, half)
    }
}

impl Instruction for Sb {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        core.store(at, Stored::Byte(self.rs2))
    }
}

impl Instruction for Sh {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        core.store(at, Stored::Half(self.rs2))
    }
}

impl Instruction for Sw {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        core.store(at, Stored::Word(self.rs2))
    }
}




















impl Instruction for Fence {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        Ok(Flow::Fall)
    }
}

impl Instruction for Ecall {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        Err(Trap::Ecall)
    }
}

impl Instruction for Ld {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for Lwu {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for Sd {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}










impl Instruction for Ebreak {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        Err(Trap::Ebreak)
    }
}
