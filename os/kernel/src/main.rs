//! The first kernel.
//!
//! No HAL, no runtime: `_start` is ours, the panic handler is ours, and the only thing it
//! knows about the machine is the console port and the exit device. Those two addresses come
//! from the same table the RTL is generated from, so this file cannot disagree with the bus.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

/// Write a device-local byte. The table's addresses, spelled once.
const CONSOLE: *mut u8 = 0x8000_0000 as *mut u8;
const EXIT: *mut u8 = 0x8000_1000 as *mut u8;

fn put(byte: u8) {
    unsafe { core::ptr::write_volatile(CONSOLE, byte) }
}

fn puts(text: &str) {
    for byte in text.bytes() {
        put(byte);
    }
}

fn exit(code: u8) -> ! {
    unsafe { core::ptr::write_volatile(EXIT, code) };
    loop {
        core::hint::spin_loop();
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    puts("Hi\n");
    exit(0)
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    puts("panic\n");
    exit(1)
}
