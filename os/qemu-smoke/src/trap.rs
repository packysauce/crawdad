//! The trap entry, and the one handler the test installs.
//!
//! The frame is every register but `x0` and `sp`, one word each, and the stores and the loads are
//! written from the same list in the same order — a mismatch is the classic trap-entry bug: it
//! does not fault, it corrupts one register, and the damage shows up wherever that value was
//! going. `tests/smoke.rs` checks it with a checksum computed while interrupts are arriving.
//!
//! There are two entries because the frame is XLEN-sized: 256 bytes of `sd` on the FU540 and 128
//! bytes of `sw` on the 32-bit control machine. Everything else here is shared.

use crate::board;

/// Ticks seen so far. One hart, and the trap itself is the only writer, so a plain `static mut`
/// with volatile accessors is the honest model — there is nothing to race with.
static mut TICKS: u32 = 0;

/// The last `mcause` the entry delivered, for the test to inspect.
static mut LAST_CAUSE: usize = 0;

pub fn ticks() -> u32 {
    unsafe { core::ptr::read_volatile(&raw const TICKS) }
}

pub fn last_cause() -> usize {
    unsafe { core::ptr::read_volatile(&raw const LAST_CAUSE) }
}

/// Machine timer interrupt: `mcause`'s interrupt bit and code 7.
///
/// The interrupt bit is the *top* bit of `mcause`, and `mcause` is XLEN wide — bit 63 on the
/// FU540, bit 31 on the 32-bit control machine. Getting this wrong does not misreport the cause:
/// the handler fails to recognise the timer, does not re-arm `mtimecmp`, and the machine traps
/// for ever without advancing. That is exactly how this was found.
#[cfg(target_pointer_width = "64")]
pub const MACHINE_TIMER: usize = (1 << 63) | 7;
#[cfg(target_pointer_width = "32")]
pub const MACHINE_TIMER: usize = (1 << 31) | 7;

#[cfg(target_pointer_width = "64")]
core::arch::global_asm!(
    ".section .text.trap",
    ".globl trap_entry",
    ".p2align 2",
    "trap_entry:",
    "    addi sp, sp, -{frame}",
    "sd ra, 8(sp)",
    "sd gp, 16(sp)",
    "sd tp, 24(sp)",
    "sd t0, 32(sp)",
    "sd t1, 40(sp)",
    "sd t2, 48(sp)",
    "sd s0, 56(sp)",
    "sd s1, 64(sp)",
    "sd a0, 72(sp)",
    "sd a1, 80(sp)",
    "sd a2, 88(sp)",
    "sd a3, 96(sp)",
    "sd a4, 104(sp)",
    "sd a5, 112(sp)",
    "sd a6, 120(sp)",
    "sd a7, 128(sp)",
    "sd s2, 136(sp)",
    "sd s3, 144(sp)",
    "sd s4, 152(sp)",
    "sd s5, 160(sp)",
    "sd s6, 168(sp)",
    "sd s7, 176(sp)",
    "sd s8, 184(sp)",
    "sd s9, 192(sp)",
    "sd s10, 200(sp)",
    "sd s11, 208(sp)",
    "sd t3, 216(sp)",
    "sd t4, 224(sp)",
    "sd t5, 232(sp)",
    "sd t6, 240(sp)",
    "    csrr a0, mcause",
    "    csrr a1, mepc",
    "    call {handler}",
    "ld ra, 8(sp)",
    "ld gp, 16(sp)",
    "ld tp, 24(sp)",
    "ld t0, 32(sp)",
    "ld t1, 40(sp)",
    "ld t2, 48(sp)",
    "ld s0, 56(sp)",
    "ld s1, 64(sp)",
    "ld a0, 72(sp)",
    "ld a1, 80(sp)",
    "ld a2, 88(sp)",
    "ld a3, 96(sp)",
    "ld a4, 104(sp)",
    "ld a5, 112(sp)",
    "ld a6, 120(sp)",
    "ld a7, 128(sp)",
    "ld s2, 136(sp)",
    "ld s3, 144(sp)",
    "ld s4, 152(sp)",
    "ld s5, 160(sp)",
    "ld s6, 168(sp)",
    "ld s7, 176(sp)",
    "ld s8, 184(sp)",
    "ld s9, 192(sp)",
    "ld s10, 200(sp)",
    "ld s11, 208(sp)",
    "ld t3, 216(sp)",
    "ld t4, 224(sp)",
    "ld t5, 232(sp)",
    "ld t6, 240(sp)",
    "    addi sp, sp, {frame}",
    "    mret",
    frame = const {256},
    handler = sym trap_handler,
);

#[cfg(target_pointer_width = "32")]
core::arch::global_asm!(
    ".section .text.trap",
    ".globl trap_entry",
    ".p2align 2",
    "trap_entry:",
    "    addi sp, sp, -{frame}",
    "sw ra, 4(sp)",
    "sw gp, 8(sp)",
    "sw tp, 12(sp)",
    "sw t0, 16(sp)",
    "sw t1, 20(sp)",
    "sw t2, 24(sp)",
    "sw s0, 28(sp)",
    "sw s1, 32(sp)",
    "sw a0, 36(sp)",
    "sw a1, 40(sp)",
    "sw a2, 44(sp)",
    "sw a3, 48(sp)",
    "sw a4, 52(sp)",
    "sw a5, 56(sp)",
    "sw a6, 60(sp)",
    "sw a7, 64(sp)",
    "sw s2, 68(sp)",
    "sw s3, 72(sp)",
    "sw s4, 76(sp)",
    "sw s5, 80(sp)",
    "sw s6, 84(sp)",
    "sw s7, 88(sp)",
    "sw s8, 92(sp)",
    "sw s9, 96(sp)",
    "sw s10, 100(sp)",
    "sw s11, 104(sp)",
    "sw t3, 108(sp)",
    "sw t4, 112(sp)",
    "sw t5, 116(sp)",
    "sw t6, 120(sp)",
    "    csrr a0, mcause",
    "    csrr a1, mepc",
    "    call {handler}",
    "lw ra, 4(sp)",
    "lw gp, 8(sp)",
    "lw tp, 12(sp)",
    "lw t0, 16(sp)",
    "lw t1, 20(sp)",
    "lw t2, 24(sp)",
    "lw s0, 28(sp)",
    "lw s1, 32(sp)",
    "lw a0, 36(sp)",
    "lw a1, 40(sp)",
    "lw a2, 44(sp)",
    "lw a3, 48(sp)",
    "lw a4, 52(sp)",
    "lw a5, 56(sp)",
    "lw a6, 60(sp)",
    "lw a7, 64(sp)",
    "lw s2, 68(sp)",
    "lw s3, 72(sp)",
    "lw s4, 76(sp)",
    "lw s5, 80(sp)",
    "lw s6, 84(sp)",
    "lw s7, 88(sp)",
    "lw s8, 92(sp)",
    "lw s9, 96(sp)",
    "lw s10, 100(sp)",
    "lw s11, 104(sp)",
    "lw t3, 108(sp)",
    "lw t4, 112(sp)",
    "lw t5, 116(sp)",
    "lw t6, 120(sp)",
    "    addi sp, sp, {frame}",
    "    mret",
    frame = const {128},
    handler = sym trap_handler,
);

/// `usize`, not `u64`: the entry hands over `mcause` and `mepc` in `a0` and `a1`, and on the
/// 32-bit machine a `u64` parameter is passed in a *pair* of registers — so a `u64` signature reads
/// `cause` as `(a1 << 32) | a0` and `epc` as whatever came next. The timer then goes unrecognised,
/// `mtimecmp` is never re-armed, and the machine traps ~475,000 times a second without advancing.
extern "C" fn trap_handler(cause: usize, epc: usize) {
    unsafe {
        core::ptr::write_volatile(&raw mut LAST_CAUSE, cause);
    }
    if cause == MACHINE_TIMER {
        unsafe {
            core::ptr::write_volatile(&raw mut TICKS, TICKS.wrapping_add(1));
        }
        // Re-arming is what clears the interrupt: the CLINT holds the timer pending until
        // `mtimecmp` moves into the future.
        board::arm(board::TICK);
    }
    let _ = epc;
}

// Bits of `mstatus` and `mie`, named once. The CSR is written with `csrs`, so what goes into the
// register is the mask itself — which is what a `Field` is for.
const MSTATUS_MIE: hal::Field = hal::Field::bit(3);
const MIE_MTIE: hal::Field = hal::Field::bit(7);

/// Install the entry and enable machine timer interrupts; the caller arms the timer.
pub fn install() {
    extern "C" {
        fn trap_entry();
    }
    unsafe {
        core::arch::asm!("csrw mtvec, {t}", t = in(reg) trap_entry as usize);
        core::arch::asm!("csrs mie, {b}", b = in(reg) MIE_MTIE.mask() as usize);
        core::arch::asm!("csrs mstatus, {b}", b = in(reg) MSTATUS_MIE.mask() as usize);
    }
}

/// Mask everything again, so a test can stop and read the counters without them moving.
pub fn shutdown() {
    unsafe {
        core::arch::asm!("csrc mstatus, {b}", b = in(reg) MSTATUS_MIE.mask() as usize);
    }
    board::disarm();
}
