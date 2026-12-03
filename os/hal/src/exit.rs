use crate::mmio::{MmioWindow, WriteOnly};

/// The byte-wide halt port provided by the machine.
pub struct ExitPort<'a> {
    window: MmioWindow<'a, WriteOnly>,
}

impl<'a> ExitPort<'a> {
    /// Bind the exit device's single-byte write register at offset zero.
    ///
    /// # Safety
    ///
    /// `window` must map the machine's exit device, whose offset-zero byte write terminates the
    /// machine with the written code. It must remain mapped and exclusive for `'a`.
    pub(crate) const unsafe fn from_mmio(window: MmioWindow<'a, WriteOnly>) -> Self {
        Self { window }
    }

    /// Request machine termination with `code`.
    pub fn write(&self, code: u8) {
        let mut register = unsafe { self.window.register::<u8, WriteOnly>(0) }
            .expect("the bound exit port was validated");
        register.write(code);
    }
}
