//! Where a character comes from.
//!
//! A computer without one is a teletype that only transmits. The two machines here differ in the
//! same way their consoles do:
//!
//! - the FU540's **UART** is full duplex, so its input is the *other half of the console's
//!   window* — `rxdata` at 0x04, whose bit 31 reads `EMPTY`;
//! - the Pocket has **no input at all** today: `pocket(clk, rst) -> SocOut` has no port for one,
//!   so its answer is [`NoInput`] and that is a statement about the machine, not a stub.
//!
//! The trait is a poll rather than an interrupt: the kernel already has one interrupt source it
//! understands (the timer), and a keyboard that arrives as "ask me again later" needs no more than
//! that. An interrupt-driven input can be added as a second implementation, which is the whole
//! point of the trait being here.

use crate::field::Field;
use crate::mmio::{MmioWindow, ReadOnly, ReadWrite};

/// A source of bytes a person produced.
pub trait Input {
    /// Bytes the device's window must cover. Zero for a machine that has none.
    const BYTES: usize;

    /// One byte, if there is one. `None` means "nothing waiting", not "the input is broken".
    fn poll(&self) -> Option<u8>;
}

/// A machine with no input device.
///
/// Not a stub: the Pocket's entity has no input port, so this is what its kernel should see — and
/// a kernel that asks whether it has a keyboard gets a truthful answer instead of a register that
/// reads zero for ever.
pub struct NoInput;

impl Input for NoInput {
    const BYTES: usize = 0;

    fn poll(&self) -> Option<u8> {
        None
    }
}

/// The receive half of SiFive's UART: `rxdata` at 0x04, bit 31 reads `EMPTY`.
///
/// Reading `rxdata` *dequeues* from the receive fifo, so `poll` is not idempotent — one call is one
/// byte, and a caller that reads twice has consumed two. That is the device's behaviour, not a
/// choice made here, and it is why the trait is called `poll` and returns a byte rather than
/// exposing a "peek".
pub struct UartInput<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl UartInput<'_> {
    /// `rxdata`, receive data and the read-back empty flag.
    pub const RXDATA: usize = 0x04;
    /// Bytes the window needs: the receive register is the last of the two a reader touches.
    pub const BYTES: usize = 0x08;
    /// `rxdata`'s read-back "fifo empty" bit — the same place as the transmitter's `FULL`, because
    /// it is the same register shape read from the other side.
    pub const EMPTY: Field = Field::bit(31);
}

impl<'a> UartInput<'a> {
    /// The window must map the machine's UART and remain mapped and exclusive for `'a`.
    ///
    /// It is the *same* window the console uses — one device, two directions — so the caller
    /// builds both from one region rather than asking the table for it twice.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }
}

impl Input for UartInput<'_> {
    const BYTES: usize = UartInput::BYTES;

    fn poll(&self) -> Option<u8> {
        let register = unsafe { self.window.register::<u32, ReadOnly>(Self::RXDATA) }
            .expect("the bound input port was validated");
        let value = register.read();
        if Self::EMPTY.is_set(value) {
            None
        } else {
            Some(value as u8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::NonNull;

    #[repr(align(4))]
    struct Device([u32; 7]);

    fn window_at<'a>(base: *mut u32, words: usize) -> MmioWindow<'a, ReadWrite> {
        unsafe {
            MmioWindow::<ReadWrite>::from_raw_parts(
                NonNull::new(base as *mut u8).unwrap(),
                words * core::mem::size_of::<u32>(),
            )
            .expect("a stack array is a valid window")
        }
    }

    /// The empty flag is the whole contract: bit 31 set means the byte underneath is not valid.
    #[test]
    fn the_uart_input_reads_the_empty_flag() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr();
        let input = unsafe { UartInput::from_window(window_at(base, 7)) };

        unsafe { base.add(UartInput::RXDATA / 4).write_volatile(UartInput::EMPTY.mask()) };
        assert_eq!(input.poll(), None, "an empty fifo is not a byte");

        unsafe { base.add(UartInput::RXDATA / 4).write_volatile(u32::from(b'k')) };
        assert_eq!(input.poll(), Some(b'k'));
    }

    /// And a machine with no keyboard says so, truthfully, rather than reading a zero.
    #[test]
    fn a_machine_with_no_input_says_so() {
        assert_eq!(NoInput::BYTES, 0);
        assert_eq!(NoInput.poll(), None);
    }
}
