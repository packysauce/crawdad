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

    /// Bring the device to a state where `poll` can see a byte. Idempotent.
    ///
    /// A console needs this (`txen`) and so does an input — the same part's **receiver** has its
    /// own enable, `rxctrl` bit 0 `rxen`, and it is **0 at reset** for exactly the same reason.
    /// Without it the RX pin's state is ignored, so a keystroke never arrives and the driver
    /// reports an empty fifo for ever: the mirror of the console bug, in the other direction.
    fn start(&self) {}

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
    /// Receiver control, whose bit 0 enables the receiver.
    pub const RXCTRL: usize = 0x0c;
    /// `rxctrl`'s enable bit — the mirror of the transmitter's, and 0 at reset.
    pub const RXEN: Field = Field::bit(0);
    /// Interrupt enables: bit 0 is the transmit watermark, bit 1 the receive one.
    pub const IE: usize = 0x10;
    /// Interrupt pending, the same bits as `ie` but read-only.
    pub const IP: usize = 0x14;
    /// `ie`'s receive-watermark bit: raise an interrupt when a byte is waiting.
    pub const RXWM: Field = Field::bit(1);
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

impl UartInput<'_> {
    /// Let the device raise an interrupt when a byte arrives.
    ///
    /// Polling is what this driver did first, and it is what every keyboard driver should not do: a
    /// byte that arrives between two polls waits for the next one, and on a machine with a timer
    /// that is up to a tick of latency for a keystroke that took a human 100 ms to make. The
    /// interrupt says "now".
    ///
    /// This is not on the [`Input`] trait because a machine's controller is what routes it: the
    /// trait is "give me a byte", and *being told* is a property of the pair. The kernel asks for
    /// it and wires the controller itself.
    pub fn enable_receive_interrupt(&self) {
        let mut register =
            unsafe { self.window.register::<u32, crate::mmio::ReadWrite>(Self::IE) }
                .expect("the bound input port was validated");
        let enabled = register.read();
        register.write(Self::RXWM.write(enabled, 1));
    }
}

impl UartInput<'_> {
    /// Is the receive interrupt enabled? The read-back a diagnostic needs, because "the interrupt
    /// is on" is a claim about a register and not about intent.
    pub fn interrupt_enabled(&self) -> bool {
        let register = unsafe { self.window.register::<u32, crate::mmio::ReadOnly>(Self::IE) }
            .expect("the bound input port was validated");
        Self::RXWM.is_set(register.read())
    }

    /// Does the device think it is interrupting? The third read-back, and the one that separates
    /// "the part is not raising" from "the line is not wired".
    pub fn interrupt_pending(&self) -> bool {
        let register = unsafe { self.window.register::<u32, crate::mmio::ReadOnly>(Self::IP) }
            .expect("the bound input port was validated");
        Self::RXWM.is_set(register.read())
    }

    /// Is the receiver on? The other half, and the one that cost three runs.
    pub fn receiver_enabled(&self) -> bool {
        let register = unsafe { self.window.register::<u32, crate::mmio::ReadOnly>(Self::RXCTRL) }
            .expect("the bound input port was validated");
        Self::RXEN.is_set(register.read())
    }
}

impl Input for UartInput<'_> {
    const BYTES: usize = UartInput::BYTES;

    fn start(&self) {
        // `rxctrl` bit 0 `rxen`, read-modify-written so `rxcnt` — the watermark — survives.
        let mut register = unsafe { self.window.register::<u32, crate::mmio::ReadWrite>(Self::RXCTRL) }
            .expect("the bound input port was validated");
        let rxctrl = register.read();
        register.write(Self::RXEN.write(rxctrl, 1));
    }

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

/// The receive half of an NS16550A: data at 0x00, the line status at 0x05 whose bit 0 is "data
/// ready".
///
/// The part `virt` has, and the one nearly every x86 machine has had since 1987 — which is why it
/// is worth a driver even though it is older than the ISA: it is the *other* 16550-shaped console,
/// and the difference from SiFive's UART is the whole argument for this trait existing. A 16550
/// does **not** need an enable, its data register is a *byte*, and its ready flag lives in a
/// second register rather than in bit 31 of the first.
///
/// Reading `RBR` dequeues, so `poll` is not idempotent here either — same reason, same note.
pub struct Ns16550Input<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl Ns16550Input<'_> {
    /// Receive buffer.
    pub const RBR: usize = 0x00;
    /// Line status: bit 0 is "data ready".
    pub const LSR: usize = 0x05;
    /// Bytes the window needs: the line status is the last register a reader touches.
    pub const BYTES: usize = 0x06;
    /// `LSR`'s "data ready" bit.
    pub const DATA_READY: Field = Field::bit(0);
}

impl<'a> Ns16550Input<'a> {
    /// The window must map the machine's 16550 and remain mapped and exclusive for `'a`. It is the
    /// same window the console writes through — one device, two directions.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }
}

impl Ns16550Input<'_> {
    /// Interrupt enable: bit 0 is "received data available".
    pub const IER: usize = 0x01;
    /// `ier`'s received-data bit.
    pub const RX_AVAILABLE: Field = Field::bit(0);

    /// Let the device raise an interrupt when a byte arrives — the 16550's version of the same
    /// sentence, one register and one bit later.
    pub fn enable_receive_interrupt(&self) {
        let mut register = unsafe { self.window.register::<u8, crate::mmio::ReadWrite>(Self::IER) }
            .expect("the bound input port was validated");
        let enabled = register.read();
        register.write(Self::RX_AVAILABLE.write(u32::from(enabled), 1) as u8);
    }
}

impl Input for Ns16550Input<'_> {
    const BYTES: usize = Ns16550Input::BYTES;

    fn poll(&self) -> Option<u8> {
        let status = unsafe { self.window.register::<u8, ReadOnly>(Self::LSR) }
            .expect("the bound input port was validated")
            .read();
        if !Self::DATA_READY.is_set(u32::from(status)) {
            return None;
        }
        let byte = unsafe { self.window.register::<u8, ReadOnly>(Self::RBR) }
            .expect("the bound input port was validated")
            .read();
        Some(byte)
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

    /// The 16550 reads its ready flag from a different register entirely — which is the whole
    /// reason a width cannot describe a console.
    #[test]
    fn the_16550_input_reads_its_line_status() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr() as *mut u8;
        let input = unsafe { Ns16550Input::from_window(window_at(base as *mut u32, 7)) };

        // Nothing ready: bit 0 of the line status is clear.
        unsafe { base.add(Ns16550Input::LSR).write_volatile(0) };
        assert_eq!(input.poll(), None);

        // Ready, with the byte in the receive buffer.
        unsafe { base.add(Ns16550Input::RBR).write_volatile(b'x') };
        unsafe { base.add(Ns16550Input::LSR).write_volatile(b'\x01') };
        assert_eq!(input.poll(), Some(b'x'));
    }

    /// And a machine with no keyboard says so, truthfully, rather than reading a zero.
    #[test]
    fn a_machine_with_no_input_says_so() {
        assert_eq!(NoInput::BYTES, 0);
        assert_eq!(NoInput.poll(), None);
    }
}
