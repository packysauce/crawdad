#![cfg_attr(target_arch = "riscv32", no_std)]
#![cfg_attr(target_arch = "riscv32", no_main)]

#[cfg(not(target_arch = "riscv32"))]
compile_error!("the PMP link check requires an RV32 target");

// Link-only harness: the entry point retains but never calls the installer.
#[cfg(target_arch = "riscv32")]
#[no_mangle]
pub unsafe extern "C" fn pmp_link_check() {
    use hal::protection::{self, pmp, PolicyRequest, Region, Rights};

    let mut backend = pmp::Backend::new(unsafe { pmp::Hardware::new() });
    let request = PolicyRequest {
        region: Region::new(0x100, 4).unwrap(),
        rights: Rights::new(true, false, false),
        context: pmp::Context::MachineLocked,
    };
    if protection::install(&mut backend, request).is_err() {
        panic!("PMP installation failed");
    }
}

#[cfg(target_arch = "riscv32")]
#[no_mangle]
pub extern "C" fn _start() -> ! {
    core::hint::black_box(pmp_link_check as unsafe extern "C" fn());
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(target_arch = "riscv32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
