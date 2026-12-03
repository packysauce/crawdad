use super::*;

impl Instruction for LrW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        core.set_reservation(Some(at));
        let word = core.word(at)?;
        core.put(self.rd, word)
    }
}

impl Instruction for ScW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let stored = core.store_if_reserved(at, core.reg(self.rs2))?;
        core.put(self.rd, stored as Word)
    }
}

impl Instruction for AmoswapW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Swap)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmoaddW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Add)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmoxorW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Xor)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmoandW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::And)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmoorW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Or)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmominW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Min)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmomaxW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Max)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmominuW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Minu)?;
        core.put(self.rd, old)
    }
}

impl Instruction for AmomaxuW {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let at = Addr::from_word(core.reg(self.rs1));
        let old = core.recycle(at, core.reg(self.rs2), Amo::Maxu)?;
        core.put(self.rd, old)
    }
}

impl Instruction for LrD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for ScD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmoswapD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmoaddD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmoxorD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmoandD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmoorD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmominD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmomaxD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmominuD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}

impl Instruction for AmomaxuD {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        crate::needs_a_wider_machine()
    }
}
