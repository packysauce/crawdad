//! A single browser-owned machine, exposing the engine's existing JSON protocol to JavaScript.

use std::cell::RefCell;

use crawdad_dap::{command, Machine};

const IMAGE: &[u8] = include_bytes!("../../../riscv/build/kernel.bin");
const INPUT_SIZE: usize = 4096;

thread_local! {
    static MACHINE: RefCell<Machine> = RefCell::new(Machine::with_image(IMAGE));
    static INPUT: RefCell<Vec<u8>> = RefCell::new(vec![0; INPUT_SIZE]);
    static OUTPUT: RefCell<String> = RefCell::new(String::new());
}

#[no_mangle]
pub extern "C" fn input_ptr() -> *mut u8 {
    INPUT.with(|input| input.borrow_mut().as_mut_ptr())
}

#[no_mangle]
pub extern "C" fn input_capacity() -> usize {
    INPUT_SIZE
}

#[no_mangle]
pub extern "C" fn execute(len: usize) -> u32 {
    if len > INPUT_SIZE {
        return 0;
    }
    INPUT.with(|input| {
        let input = input.borrow();
        let Ok(line) = std::str::from_utf8(&input[..len]) else {
            return 0;
        };
        MACHINE.with(|machine| {
            let mut machine = machine.borrow_mut();
            OUTPUT.with(|output| *output.borrow_mut() = command(&mut machine, line));
        });
        1
    })
}

#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with(|output| output.borrow().len())
}
