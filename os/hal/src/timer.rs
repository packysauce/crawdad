use crate::mmio::{MmioWindow, ReadOnly, ReadWrite, WriteOnly};

/// A CLINT-shaped counter and compare register on a 32-bit bus.
pub struct TimerPort<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl<'a> TimerPort<'a> {
    /// The two 64-bit registers, accessed as four aligned words.
    pub const BYTES: usize = 16;

    /// # Safety
    ///
    /// The window must exclusively map a CLINT-shaped timer for `'a`, with readable 32-bit
    /// counter words at offsets 0 and 4 and writable compare words at offsets 8 and 12.
    pub(crate) const unsafe fn from_mmio(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }

    fn read_word(&self, offset: usize) -> u32 {
        let register = unsafe { self.window.register::<u32, ReadOnly>(offset) }
            .expect("the bound timer port was validated");
        register.read()
    }

    fn write_word(&self, offset: usize, value: u32) {
        let mut register = unsafe { self.window.register::<u32, WriteOnly>(offset) }
            .expect("the bound timer port was validated");
        register.write(value);
    }

    /// Read a consistent counter across a low-word rollover.
    pub fn now(&self) -> u64 {
        loop {
            let high = self.read_word(4);
            let low = self.read_word(0);
            if high == self.read_word(4) {
                return (u64::from(high) << 32) | u64::from(low);
            }
        }
    }

    /// Set the compare without a transient early interrupt on a 32-bit bus.
    pub fn set_compare(&self, value: u64) {
        self.write_word(12, u32::MAX);
        self.write_word(8, value as u32);
        self.write_word(12, (value >> 32) as u32);
    }
}
