use super::*;

impl Instruction for Mret {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {
        let status = Mstatus(core.csr(Csr::Mstatus));
        core.set_csr(Csr::Mstatus, status.leave_trap().0);
        Ok(Flow::To(Addr::from_word(core.csr(Csr::Mepc))))
    }
}
