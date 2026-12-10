//! Where a character comes from.
//!
//! A computer without one is a teletype that only transmits. The two machines here differ in the
//! same way their consoles do:
//!
//! - the FU540's **UART** is full duplex, so its input is the *other half of the console's
//!   window* — `rxdata` at 0x04, whose bit 31 reads `EMPTY`;
//! - the Pocket has a **pad**: sixteen buttons on the `keys` port, edge-detected in the device so a
//!   press is a word and an interrupt. Its input is [`ButtonInput`], and the difference from a UART
//!   is what the bytes *mean* rather than how they arrive.
//!
//! The trait is a poll rather than an interrupt: the kernel already has one interrupt source it
//! understands (the timer), and a keyboard that arrives as "ask me again later" needs no more than
//! that. An interrupt-driven input can be added as a second implementation, which is the whole
//! point of the trait being here.

use core::cell::Cell;

use crate::Field;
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

/// The Pocket's pad: a sixteen-bit word of buttons pressed since the last read.
///
/// Not a UART wearing a hat. The device hands over a *set* of buttons rather than a queue of bytes,
/// reading clears it, and the interrupt is the same word being non-zero — so a driver that polls and
/// a driver that takes the interrupt are reading the same fact. The bytes this produces are
/// scancodes, not characters: a button's bit, in hex (`0`..`9`, `a`..`f`), which is a name for the
/// key that does not need a table and cannot silently drift from the wiring.
///
/// The word can hold more than one button, because a person can press two at once and the device
/// reports the set. So the rest of the set is kept in a `Cell` and handed out one scancode per
/// `poll`, which is what the trait's shape asks for: one byte, or none.
pub struct ButtonInput<'a> {
    window: MmioWindow<'a, ReadWrite>,
    /// Buttons from the last read that have not been handed out yet.
    queued: Cell<u16>,
}

impl ButtonInput<'_> {
    /// The key register: pressed-since-last-read, cleared by the read.
    pub const KEYS: usize = 0x00;
    /// Bytes the window needs: one word.
    pub const BYTES: usize = 0x04;
}

impl<'a> ButtonInput<'a> {
    /// The window must map the machine's pad and remain mapped and exclusive for `'a`.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self {
            window,
            queued: Cell::new(0),
        }
    }
}

impl ButtonInput<'_> {
    /// The scancode for a button bit: the bit's number in hex, so button 0 is `b'0'` and button 10
    /// is `b'a'`. A key's *name* is the wiring's, and this is the wiring in a character.
    pub const fn scancode(bit: u32) -> u8 {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        DIGITS[(bit & 15) as usize]
    }

    /// Every button currently held, as the device last reported it. For a diagnostic, not a
    /// keyboard: taking the set is the same as reading the register, so this consumes it.
    pub fn take(&self) -> u16 {
        let register = unsafe { self.window.register::<u32, ReadOnly>(Self::KEYS) }
            .expect("the bound input port was validated");
        register.read() as u16
    }
}

impl Input for ButtonInput<'_> {
    const BYTES: usize = ButtonInput::BYTES;

    fn poll(&self) -> Option<u8> {
        let mut pending = self.queued.get();
        if pending == 0 {
            pending = self.take();
        }
        if pending == 0 {
            return None;
        }
        // The lowest set bit, so a two-button press comes out in a fixed order rather than in the
        // order the wires happen to settle.
        let bit = pending.trailing_zeros();
        self.queued.set(pending & (pending - 1));
        Some(Self::scancode(bit))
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

    /// The pad's contract: reading takes the set, so two buttons pressed at once come out as two
    /// scancodes and the second `poll` reads nothing — the device's word is a set, not a queue, and
    /// this is where that is made to look like one.
    #[test]
    fn a_button_press_is_a_scancode_and_the_set_is_drained() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr();
        let input = unsafe { ButtonInput::from_window(window_at(base, 7)) };

        // The register is a word (`rdata as u32`), not a halfword: the device zero-extends.
        unsafe { base.write_volatile(0) };
        assert_eq!(input.poll(), None, "nobody is holding anything");

        // Buttons 4 and 10: A and, say, R1.
        unsafe { base.write_volatile(1 << 4 | 1 << 10) };
        assert_eq!(input.poll(), Some(b'4'), "the lowest bit first");
        assert_eq!(input.poll(), Some(b'a'), "then the other, from the held set");
        // In silicon the read that took the word cleared it; a stack array cannot. Writing the zero
        // that clear would have produced is this fixture's way of saying the device is empty.
        unsafe { base.write_volatile(0) };
        assert_eq!(input.poll(), None, "and the set is drained");
    }

    /// The scancode is the bit's number in hex, which is the wiring's own name for the key — so a
    /// kernel that prints what it got is printing the truth rather than a table's opinion.
    #[test]
    fn a_scancode_names_the_bit() {
        assert_eq!(ButtonInput::scancode(0), b'0');
        assert_eq!(ButtonInput::scancode(9), b'9');
        assert_eq!(ButtonInput::scancode(10), b'a');
        assert_eq!(ButtonInput::scancode(15), b'f');
    }

    /// And a machine with no keyboard says so, truthfully, rather than reading a zero.
    #[test]
    fn a_machine_with_no_input_says_so() {
        assert_eq!(NoInput::BYTES, 0);
        assert_eq!(NoInput.poll(), None);
    }
}
