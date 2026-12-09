//! The console as a **behaviour**, not a register layout.
//!
//! There is no such thing as "the console device". The Pocket's takes one byte per store; the
//! FU540's SiFive UART takes a *word*, ignores writes while its transmit fifo is full, and does
//! nothing at all until `txen` is set — three device-specific actions that no width can express.
//! A byte written to the second one before `txen` is accepted and dropped, which is why this is a
//! trait with two implementations rather than a register offset in a table cell.
//!
//! The trait is deliberately tiny: `start` once, `putc` per byte. Everything above it — the text
//! layer, the kernel's log — works against the trait and does not know which part it is on.

use crate::field::Field;
use crate::mmio::{MmioWindow, ReadWrite, WriteOnly};

/// A byte sink a machine provides.
pub trait Console {
    /// Bytes the device's window must cover.
    const BYTES: usize;

    /// Bring the device to a state where `putc` transmits. Idempotent, and called once before the
    /// first byte; a device that needs nothing does nothing.
    fn start(&self) {}

    /// Transmit one byte, waiting for room if the device has a fifo.
    fn putc(&self, byte: u8);
}

/// A console whose window *is* its transmit register: one store per byte.
///
/// This is the Pocket's. It has no flow control and no enable, so both of the awkward parts of the
/// trait are empty here.
pub struct ByteConsole<'a> {
    window: MmioWindow<'a, WriteOnly>,
}

impl<'a> ByteConsole<'a> {
    /// The window must map the machine's console device, whose offset-zero byte write transmits.
    /// It must remain mapped and exclusive for `'a`.
    pub const unsafe fn from_window(window: MmioWindow<'a, WriteOnly>) -> Self {
        Self { window }
    }
}

impl Console for ByteConsole<'_> {
    const BYTES: usize = 1;

    fn putc(&self, byte: u8) {
        let mut register = unsafe { self.window.register::<u8, WriteOnly>(0) }
            .expect("the bound console port was validated");
        register.write(byte);
    }
}

/// A console with a transmit fifo and an enable: SiFive's UART, as on the FU540.
///
/// The three facts a width cannot carry, in the order they bite:
///
/// - `txctrl` bit 0 is `txen` and **it is 0 at reset**. Writes before `start` are dropped.
/// - `txdata` bit 31 **reads back `FULL`**, and writes are *ignored* while it is set.
/// - the registers are **32-bit and naturally aligned**; a byte-sized access is not a narrower
///   access, it is an unsupported one.
pub struct FifoConsole<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl FifoConsole<'_> {
    /// `txdata`, transmit data and the read-back full flag.
    pub const TXDATA: usize = 0x00;
    /// `txctrl`, transmit control: bit 0 `txen`, bit 1 `nstop`.
    pub const TXCTRL: usize = 0x08;
    /// `div`, the baud-rate divisor.
    pub const DIV: usize = 0x18;
    /// Bytes the window needs: `div` is the last register, and it is one word wide.
    pub const BYTES: usize = 0x1c;
    /// `txctrl`'s enable bit — bit 0 of the register, per the manual.
    pub const TXEN: Field = Field::bit(0);
    /// `txdata`'s read-back "fifo full" bit — bit 31 of the same word as the byte.
    pub const FULL: Field = Field::bit(31);
}

impl<'a> FifoConsole<'a> {
    /// The window must map the machine's UART and remain mapped and exclusive for `'a`.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }

    fn read(&self, offset: usize) -> u32 {
        let register = unsafe { self.window.register::<u32, crate::mmio::ReadOnly>(offset) }
            .expect("the bound console port was validated");
        register.read()
    }

    fn write(&self, offset: usize, value: u32) {
        let mut register = unsafe { self.window.register::<u32, crate::mmio::WriteOnly>(offset) }
            .expect("the bound console port was validated");
        register.write(value);
    }

    /// Is there room in the transmit fifo?
    pub fn ready(&self) -> bool {
        !Self::FULL.is_set(self.read(Self::TXDATA))
    }
}

impl Console for FifoConsole<'_> {
    const BYTES: usize = FifoConsole::BYTES;

    fn start(&self) {
        // `txen` and one stop bit. The divisor is left alone: QEMU ignores it, and a board that
        // needs it sets it through `set_divisor` before the first byte.
        // Read-modify-write through the field, so `nstop` and the watermark keep whatever the
        // firmware that ran before us left them as.
        let txctrl = self.read(Self::TXCTRL);
        self.write(Self::TXCTRL, Self::TXEN.write(txctrl, 1));
    }

    fn putc(&self, byte: u8) {
        // Bounded: a fifo that never drains is a broken device, and a console that hangs the whole
        // kernel is worse than one that drops a byte and says so later.
        for _ in 0..Self::SPINS {
            if self.ready() {
                break;
            }
        }
        self.write(Self::TXDATA, u32::from(byte));
    }
}

impl FifoConsole<'_> {
    /// How long `putc` waits for room before writing anyway.
    const SPINS: u32 = 1_000_000;

    /// Set the baud-rate divisor. A no-op on the wire in an emulator, and required on a board.
    pub fn set_divisor(&self, divisor: u32) {
        self.write(Self::DIV, divisor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::NonNull;

    /// A device the test owns. The window is a raw pointer into this stack array, taken *before*
    /// the port is built so the checks can still read it — the borrow the port holds is the point.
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

    /// One store, one byte, at offset zero.
    #[test]
    fn the_byte_console_writes_its_register() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr();
        let bytes = unsafe {
            MmioWindow::<WriteOnly>::from_raw_parts(NonNull::new(base as *mut u8).unwrap(), 4)
                .expect("a stack array is a valid window")
        };
        let console = unsafe { ByteConsole::from_window(bytes) };

        console.putc(b'A');
        // Little-endian: the byte is the low half's first byte.
        assert_eq!(unsafe { base.read_volatile() } & 0xff, u32::from(b'A'));
    }

    /// The fifo console's three awkward facts, each asserted rather than described.
    #[test]
    fn the_fifo_console_waits_for_room_and_writes_a_word() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr();
        let console = unsafe { FifoConsole::from_window(window_at(base, 7)) };
        let at = |offset: usize| unsafe { base.add(offset / 4).read_volatile() };

        // Not started: nothing has touched `txctrl`.
        assert_eq!(at(FifoConsole::TXCTRL), 0);
        console.start();
        assert!(FifoConsole::TXEN.is_set(at(FifoConsole::TXCTRL)));

        // Room: the byte goes into bits 7:0 of a *word* at offset 0, not into a byte lane.
        assert!(console.ready());
        console.putc(b'Z');
        assert_eq!(at(FifoConsole::TXDATA), u32::from(b'Z'));

        // Full: `ready` says so and `putc` waits on it. The wait is bounded, so the write happens
        // anyway — a console that hangs the kernel is worse than one dropped byte.
        unsafe { base.write_volatile(FifoConsole::FULL.mask()) };
        assert!(!console.ready());
        console.putc(b'Q');
        assert_eq!(at(FifoConsole::TXDATA), u32::from(b'Q'));

        console.set_divisor(139);
        assert_eq!(at(FifoConsole::DIV), 139);
    }

    /// The trait is what the layer above sees, and it is enough to write through.
    #[test]
    fn a_console_can_be_used_through_the_trait() {
        let mut device = Device([0; 7]);
        let base = device.0.as_mut_ptr();
        let console = unsafe { FifoConsole::from_window(window_at(base, 7)) };
        fn log<C: Console>(console: &C, text: &str) {
            console.start();
            for byte in text.bytes() {
                console.putc(byte);
            }
        }
        log(&console, "Hi");
        // The last byte is what is left in the transmit register, as on any fifo.
        assert_eq!(unsafe { base.read_volatile() }, u32::from(b'i'));
    }
}
