//! The screen: a one-bit text layer, and the log a headless run reads.
//!
//! A [`Display`] is the kernel's way to be read. It draws glyphs into the framebuffer window its
//! machine declares and writes the same bytes to the console device, because the two are different
//! readers of one stream: the screen is what a person sees, and the console is what a bench or a
//! host with a terminal can check.
//!
//! # Why cells are drawn here and not by the video
//!
//! The layer is pixels, not character cells, and the text arrives already exploded into bits. The
//! alternative — a cell array the video turned into glyphs — would put the font in the pixel clock
//! domain, where it costs a ROM and a fetch per pixel, and would mean the kernel could not change
//! the font it has anyway. Bits are also what a scanout wants: the video reads one byte, shifts out
//! eight pixels, and needs nothing else to know.
//!
//! # No allocator, no `core::fmt`
//!
//! [`Display::print`] takes a `&str` and [`Display::number`] a `u32`, in the same spirit as the
//! scheduler: a formatter would pull in machinery the kernel has no heap for, and a panic path
//! that allocates is a panic path that can fail.

use core::cell::Cell;

use crate::mmio::{MmioWindow, Register, WriteOnly};

/// A byte stream sent to the machine's console port.
pub struct ConsolePort<'a> {
    window: MmioWindow<'a, WriteOnly>,
}

impl ConsolePort<'_> {
    /// Write one byte to the console's single-byte port.
    pub fn write(&self, byte: u8) {
        let mut register = unsafe { self.window.register::<u8, WriteOnly>(0) }
            .expect("the bound console port was validated");
        register.write(byte);
    }
}

/// A text screen the kernel writes on, in the machine's smallest picture.
///
/// The layer is the top of the video's picture: 40 columns by 15 rows of 8x8 cells, so 320x120
/// pixels at one bit each — 4,800 bytes, under a third of the 16 KiB of block RAM this machine
/// has, where a 320x240 8bpp buffer (76,800 bytes) would need the DRAM window nothing answers yet.
/// Bits are packed a row at a time, most significant bit leftmost.
///
/// The bottom half of the picture is left alone, so the video's gradient and the kernel's text are
/// visible at once: the one thing this display cannot do is hide a broken scanout.
pub struct Display<'a> {
    /// The text layer's bounded, write-only window.
    screen: MmioWindow<'a, WriteOnly>,
    /// The console device: the same bytes, for a harness or a host with a terminal.
    console: Option<ConsolePort<'a>>,
    /// The next cell, row-major. Interior mutability for the reason the scheduler has it: one
    /// hart, and two tasks may draw between polls.
    at: Cell<u32>,
}

// SAFETY: one hart, exactly as for `Task` and `Ticker` in `schedule`. Only code running on this
// core touches the cursor, and no poll can run while another does.
unsafe impl Sync for Display<'_> {}

impl<'a> Display<'a> {
    /// Pixels across one cell, and therefore the font's box.
    pub const GLYPH: u32 = 8;
    /// Cells across the layer: the picture's 320 pixels, eight to a cell.
    pub const COLUMNS: u32 = 40;
    /// Cells down the layer: half the picture's 240 lines.
    pub const ROWS: u32 = 15;
    /// Pixels across the layer.
    pub const WIDTH: u32 = Self::COLUMNS * Self::GLYPH;
    /// Pixels down the layer.
    pub const HEIGHT: u32 = Self::ROWS * Self::GLYPH;
    /// Bytes across one line of pixels.
    pub const STRIDE: u32 = Self::WIDTH / 8;
    /// Bytes the layer occupies: what the machine's window has to hold.
    pub const BYTES: u32 = Self::STRIDE * Self::HEIGHT;
    /// Cells on the layer.
    const CELLS: u32 = Self::COLUMNS * Self::ROWS;

    /// Bind the framebuffer and optional byte console to the text layer.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `screen` is the framebuffer device and supports byte writes
    /// throughout the first `BYTES` bytes and aligned word writes throughout the same range.
    /// `console`, when present, must be the one-byte write port at offset zero. The windows must
    /// remain mapped and exclusive for `'a`.
    pub(crate) const unsafe fn from_mmio(
        screen: MmioWindow<'a, WriteOnly>,
        console: Option<MmioWindow<'a, WriteOnly>>,
    ) -> Display<'a> {
        Display {
            screen,
            console: match console {
                Some(window) => Some(ConsolePort { window }),
                None => None,
            },
            at: Cell::new(0),
        }
    }

    /// Blank the layer and go back to the top left.
    ///
    /// Word stores, because the bus is 32 bits wide and a byte at a time would be four times the
    /// transactions for the same zeroes.
    pub fn clear(&self) {
        for word in 0..(Self::BYTES / 4) {
            let mut register = self.word_register((word * 4) as usize);
            register.write(0);
        }
        self.at.set(0);
    }

    /// Draw `text`, and log it.
    ///
    /// `\n` starts a new row and wraps back to the top; anything unprintable other than `\n` is
    /// dropped rather than drawn as a stray box.
    pub fn print(&self, text: &str) {
        for byte in text.bytes() {
            self.emit(byte);
        }
    }

    /// Draw `n` in decimal.
    ///
    /// Ten characters is the most a `u32` can take, and the buffer is on the stack, so this needs
    /// neither a formatter nor an allocator.
    pub fn number(&self, mut n: u32) {
        let mut digits = [0u8; 10];
        let mut at = digits.len();
        loop {
            at -= 1;
            digits[at] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        for &digit in &digits[at..] {
            self.emit(digit);
        }
    }

    /// The machine's console port, when one was bound alongside the display.
    pub fn console(&self) -> Option<&ConsolePort<'a>> {
        self.console.as_ref()
    }

    /// One byte: log it, then place it.
    fn emit(&self, byte: u8) {
        if let Some(console) = &self.console {
            console.write(byte);
        }
        match byte {
            b'\n' => {
                let row = self.at.get() / Self::COLUMNS + 1;
                self.at.set(if row >= Self::ROWS {
                    0
                } else {
                    row * Self::COLUMNS
                });
            }
            0x20..=0x7e => {
                self.draw(self.at.get(), byte);
                let next = self.at.get() + 1;
                self.at.set(if next >= Self::CELLS { 0 } else { next });
            }
            _ => {}
        }
    }

    /// The eight rows of `byte`'s glyph, one byte per pixel row, at cell `at`.
    fn draw(&self, at: u32, byte: u8) {
        let column = at % Self::COLUMNS;
        let row = at / Self::COLUMNS;
        let glyph = (byte - 0x20) as u32 * Self::GLYPH;
        for line in 0..Self::GLYPH {
            let bits = FONT[(glyph + line) as usize];
            let offset = (row * Self::GLYPH + line) * Self::STRIDE + column;
            let mut register = self.byte_register(offset as usize);
            register.write(bits);
        }
    }

    fn word_register(&self, offset: usize) -> Register<'_, u32, WriteOnly> {
        unsafe { self.screen.register::<u32, WriteOnly>(offset) }
            .expect("the validated framebuffer contains every clear word")
    }

    fn byte_register(&self, offset: usize) -> Register<'_, u8, WriteOnly> {
        unsafe { self.screen.register::<u8, WriteOnly>(offset) }
            .expect("the display cursor stays inside the validated framebuffer")
    }
}
/// Every printable ASCII glyph (0x20 through 0x7e), eight rows each.
///
/// Five columns wide in an eight-pixel cell, left-aligned in the high bits of each row, so bit 7
/// is the leftmost pixel and the low three bits are always clear. Authored for this display
/// rather than imported: a font is a decision about this machine's picture, and 760 bytes of
/// `const` is cheaper than a dependency the kernel cannot link.
const FONT: [u8; 95 * 8] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x00, 0x20, 0x00,
    0x50, 0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x50, 0x50, 0xf8, 0x50, 0xf8, 0x50, 0x50, 0x00,
    0x20, 0x78, 0xa0, 0x70, 0x28, 0xf0, 0x20, 0x00,
    0xc0, 0xc8, 0x10, 0x20, 0x40, 0x98, 0x18, 0x00,
    0x60, 0x90, 0xa0, 0x40, 0xa8, 0x90, 0x68, 0x00,
    0x20, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x20, 0x40, 0x80, 0x80, 0x80, 0x40, 0x20, 0x00,
    0x20, 0x10, 0x08, 0x08, 0x08, 0x10, 0x20, 0x00,
    0x00, 0xa8, 0x70, 0xf8, 0x70, 0xa8, 0x00, 0x00,
    0x00, 0x20, 0x20, 0xf8, 0x20, 0x20, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x30, 0x20, 0x40, 0x00,
    0x00, 0x00, 0x00, 0xf8, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x60, 0x60, 0x00,
    0x08, 0x08, 0x10, 0x20, 0x40, 0x80, 0x80, 0x00,
    0x70, 0x88, 0x98, 0xa8, 0xc8, 0x88, 0x70, 0x00,
    0x20, 0x60, 0x20, 0x20, 0x20, 0x20, 0x70, 0x00,
    0x70, 0x88, 0x08, 0x10, 0x20, 0x40, 0xf8, 0x00,
    0xf8, 0x10, 0x20, 0x10, 0x08, 0x88, 0x70, 0x00,
    0x10, 0x30, 0x50, 0x90, 0xf8, 0x10, 0x10, 0x00,
    0xf8, 0x80, 0xf0, 0x08, 0x08, 0x88, 0x70, 0x00,
    0x30, 0x40, 0x80, 0xf0, 0x88, 0x88, 0x70, 0x00,
    0xf8, 0x08, 0x10, 0x20, 0x40, 0x40, 0x40, 0x00,
    0x70, 0x88, 0x88, 0x70, 0x88, 0x88, 0x70, 0x00,
    0x70, 0x88, 0x88, 0x78, 0x08, 0x10, 0x60, 0x00,
    0x00, 0x60, 0x60, 0x00, 0x60, 0x60, 0x00, 0x00,
    0x00, 0x60, 0x60, 0x00, 0x60, 0x20, 0x40, 0x00,
    0x10, 0x20, 0x40, 0x80, 0x40, 0x20, 0x10, 0x00,
    0x00, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0x00, 0x00,
    0x80, 0x40, 0x20, 0x10, 0x20, 0x40, 0x80, 0x00,
    0x70, 0x88, 0x08, 0x10, 0x20, 0x00, 0x20, 0x00,
    0x70, 0x88, 0xb8, 0xa8, 0xb8, 0x80, 0x70, 0x00,
    0x70, 0x88, 0x88, 0xf8, 0x88, 0x88, 0x88, 0x00,
    0xf0, 0x88, 0x88, 0xf0, 0x88, 0x88, 0xf0, 0x00,
    0x70, 0x88, 0x80, 0x80, 0x80, 0x88, 0x70, 0x00,
    0xe0, 0x90, 0x88, 0x88, 0x88, 0x90, 0xe0, 0x00,
    0xf8, 0x80, 0x80, 0xf0, 0x80, 0x80, 0xf8, 0x00,
    0xf8, 0x80, 0x80, 0xf0, 0x80, 0x80, 0x80, 0x00,
    0x70, 0x88, 0x80, 0xb8, 0x88, 0x88, 0x78, 0x00,
    0x88, 0x88, 0x88, 0xf8, 0x88, 0x88, 0x88, 0x00,
    0x70, 0x20, 0x20, 0x20, 0x20, 0x20, 0x70, 0x00,
    0x38, 0x10, 0x10, 0x10, 0x10, 0x90, 0x60, 0x00,
    0x88, 0x90, 0xa0, 0xc0, 0xa0, 0x90, 0x88, 0x00,
    0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0xf8, 0x00,
    0x88, 0xd8, 0xa8, 0xa8, 0x88, 0x88, 0x88, 0x00,
    0x88, 0xc8, 0xa8, 0x98, 0x88, 0x88, 0x88, 0x00,
    0x70, 0x88, 0x88, 0x88, 0x88, 0x88, 0x70, 0x00,
    0xf0, 0x88, 0x88, 0xf0, 0x80, 0x80, 0x80, 0x00,
    0x70, 0x88, 0x88, 0x88, 0xa8, 0x90, 0x68, 0x00,
    0xf0, 0x88, 0x88, 0xf0, 0xa0, 0x90, 0x88, 0x00,
    0x78, 0x80, 0x80, 0x70, 0x08, 0x08, 0xf0, 0x00,
    0xf8, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x00,
    0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x70, 0x00,
    0x88, 0x88, 0x88, 0x88, 0x88, 0x50, 0x20, 0x00,
    0x88, 0x88, 0x88, 0xa8, 0xa8, 0xd8, 0x88, 0x00,
    0x88, 0x88, 0x50, 0x20, 0x50, 0x88, 0x88, 0x00,
    0x88, 0x88, 0x50, 0x20, 0x20, 0x20, 0x20, 0x00,
    0xf8, 0x08, 0x10, 0x20, 0x40, 0x80, 0xf8, 0x00,
    0x70, 0x40, 0x40, 0x40, 0x40, 0x40, 0x70, 0x00,
    0x80, 0x80, 0x40, 0x20, 0x10, 0x08, 0x08, 0x00,
    0x70, 0x10, 0x10, 0x10, 0x10, 0x10, 0x70, 0x00,
    0x20, 0x50, 0x88, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x00,
    0x40, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x70, 0x08, 0x78, 0x88, 0x78, 0x00,
    0x80, 0x80, 0xf0, 0x88, 0x88, 0x88, 0xf0, 0x00,
    0x00, 0x00, 0x70, 0x80, 0x80, 0x80, 0x70, 0x00,
    0x08, 0x08, 0x78, 0x88, 0x88, 0x88, 0x78, 0x00,
    0x00, 0x00, 0x70, 0x88, 0xf8, 0x80, 0x70, 0x00,
    0x30, 0x40, 0x40, 0xf0, 0x40, 0x40, 0x40, 0x00,
    0x00, 0x78, 0x88, 0x88, 0x78, 0x08, 0x70, 0x00,
    0x80, 0x80, 0xf0, 0x88, 0x88, 0x88, 0x88, 0x00,
    0x20, 0x00, 0x60, 0x20, 0x20, 0x20, 0x70, 0x00,
    0x10, 0x00, 0x30, 0x10, 0x10, 0x90, 0x60, 0x00,
    0x80, 0x80, 0x90, 0xa0, 0xc0, 0xa0, 0x90, 0x00,
    0x60, 0x20, 0x20, 0x20, 0x20, 0x20, 0x70, 0x00,
    0x00, 0x00, 0xd0, 0xa8, 0xa8, 0xa8, 0x88, 0x00,
    0x00, 0x00, 0xf0, 0x88, 0x88, 0x88, 0x88, 0x00,
    0x00, 0x00, 0x70, 0x88, 0x88, 0x88, 0x70, 0x00,
    0x00, 0x00, 0xf0, 0x88, 0xf0, 0x80, 0x80, 0x00,
    0x00, 0x00, 0x78, 0x88, 0x78, 0x08, 0x08, 0x00,
    0x00, 0x00, 0xb0, 0xc8, 0x80, 0x80, 0x80, 0x00,
    0x00, 0x00, 0x70, 0x80, 0x70, 0x08, 0xf0, 0x00,
    0x40, 0x40, 0xf0, 0x40, 0x40, 0x48, 0x30, 0x00,
    0x00, 0x00, 0x88, 0x88, 0x88, 0x98, 0x68, 0x00,
    0x00, 0x00, 0x88, 0x88, 0x88, 0x50, 0x20, 0x00,
    0x00, 0x00, 0x88, 0x88, 0xa8, 0xa8, 0x50, 0x00,
    0x00, 0x00, 0x88, 0x50, 0x20, 0x50, 0x88, 0x00,
    0x00, 0x00, 0x88, 0x88, 0x78, 0x08, 0x70, 0x00,
    0x00, 0x00, 0xf8, 0x10, 0x20, 0x40, 0xf8, 0x00,
    0x18, 0x20, 0x20, 0x40, 0x20, 0x20, 0x18, 0x00,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x00,
    0xc0, 0x20, 0x20, 0x10, 0x20, 0x20, 0xc0, 0x00,
    0x00, 0x00, 0x48, 0xa8, 0x90, 0x00, 0x00, 0x00,

];

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(align(4))]
    #[derive(Debug, PartialEq, Eq)]
    struct Pixels([u8; Display::BYTES as usize]);

    impl core::ops::Deref for Pixels {
        type Target = [u8; Display::BYTES as usize];

        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl core::ops::DerefMut for Pixels {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.0
        }
    }

    /// A display drawing into this host's stack. The pointers are to locals the test keeps alive,
    /// which is why the arrays are made before the display and never moved afterwards.
    fn on<'a>(pixels: &'a mut Pixels, log: Option<&'a mut [u8; 4]>) -> Display<'a> {
        let screen = unsafe {
            MmioWindow::<WriteOnly>::from_raw_parts(
                core::ptr::NonNull::new(pixels.0.as_mut_ptr()).unwrap(),
                pixels.0.len(),
            )
        }
        .unwrap();
        let console = log.map(|log| unsafe {
            MmioWindow::<WriteOnly>::from_raw_parts(
                core::ptr::NonNull::new(log.as_mut_ptr()).unwrap(),
                log.len(),
            )
        })
        .transpose()
        .unwrap();
        unsafe { Display::from_mmio(screen, console) }
    }

    /// The number the docs and the region's description quote, kept honest by the thing that
    /// computes it.
    #[test]
    fn the_layer_is_the_size_the_docs_quote() {
        assert_eq!(Display::WIDTH, 320);
        assert_eq!(Display::HEIGHT, 120);
        assert_eq!(Display::STRIDE, Display::WIDTH / 8);
        assert_eq!(Display::BYTES, 4_800);
        assert_eq!(Display::BYTES, Display::STRIDE * Display::HEIGHT);
    }

    /// The blit shifts a byte into a cell, so a glyph column outside the high five bits would draw
    /// into the cell beside it.
    #[test]
    fn every_glyph_fits_its_five_columns() {
        for row in FONT {
            assert_eq!(row & 0x07, 0, "a glyph row uses a column outside its cell");
        }
    }

    #[test]
    fn clear_blanks_the_layer() {
        let mut pixels = Pixels([0xffu8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        on(&mut pixels, Some(&mut log)).clear();
        assert!(pixels.iter().all(|&byte| byte == 0));
    }

    #[test]
    fn clear_homes_the_cursor() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        {
            let display = on(&mut pixels, Some(&mut log));
            display.print("T


");
            display.clear();
            display.print("T");
        }
        assert_eq!(pixels[0], FONT[(b'T' - 0x20) as usize * 8]);
    }

    #[test]
    fn print_draws_the_glyph_at_the_cursor() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        on(&mut pixels, Some(&mut log)).print("H");
        for line in 0..Display::GLYPH as usize {
            let row = line * Display::STRIDE as usize;
            let bits = FONT[(b'H' - 0x20) as usize * 8 + line];
            assert_eq!(pixels[row], bits, "glyph row {line}");
            assert_eq!(pixels[row + 1], 0, "the cell beside the glyph, row {line}");
        }
    }

    #[test]
    fn a_newline_starts_the_row_below() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        on(&mut pixels, Some(&mut log)).print("\nT");
        let second_row = Display::GLYPH * Display::STRIDE;
        assert_eq!(pixels[second_row as usize], FONT[(b'T' - 0x20) as usize * 8]);
    }

    #[test]
    fn the_cursor_wraps_back_to_the_top_and_beside_it() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        {
            let display = on(&mut pixels, Some(&mut log));
            // Past the last row: back to the top left.
            for _ in 0..Display::ROWS {
                display.print("\n");
            }
            display.print("T");
        }
        assert_eq!(pixels[0], FONT[(b'T' - 0x20) as usize * 8]);
        // Past the last column: the next row.
        {
            let display = on(&mut pixels, Some(&mut log));
            display.clear();
            for _ in 0..Display::COLUMNS {
                display.print(".");
            }
            display.print("T");
        }
        assert_eq!(
            pixels[(Display::GLYPH * Display::STRIDE) as usize],
            FONT[(b'T' - 0x20) as usize * 8]
        );
    }

    #[test]
    fn number_draws_what_its_digits_would() {
        let mut counted = Pixels([0u8; Display::BYTES as usize]);
        let mut spelled = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        on(&mut counted, Some(&mut log)).number(1_208);
        on(&mut spelled, Some(&mut log)).print("1208");
        assert_eq!(counted, spelled);
    }

    #[test]
    fn an_unprintable_byte_draws_nothing() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        {
            let display = on(&mut pixels, Some(&mut log));
            display.print("	");
            display.print("T");
        }
        assert_eq!(pixels[0], FONT[(b'T' - 0x20) as usize * 8]);
    }

    /// The console is a port, not a buffer: every write lands on the same address, so this can
    /// only prove the last byte the display mirrored. The stream itself is what the machine's
    /// bench reads off the bus.
    #[test]
    fn print_mirrors_its_last_byte_to_the_log() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        let mut log = [0u8; 4];
        on(&mut pixels, Some(&mut log)).print("Hi\n");
        assert_eq!(log[0], b'\n');
    }

    /// A machine may have a screen and no console reader, and drawing must not need one.
    #[test]
    fn a_display_without_a_log_still_draws() {
        let mut pixels = Pixels([0u8; Display::BYTES as usize]);
        {
            let display = on(&mut pixels, None);
            display.print("T");
        }
        assert_eq!(pixels[0], FONT[(b'T' - 0x20) as usize * 8]);
    }
}
