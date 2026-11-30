#!/usr/bin/env bash
# Runs once after the container is created. Keeps work out of the image build so edits here
# are cheap, and verifies the toolchain rather than assuming it.
set -u   # no -e: these are probes, and `iverilog -V | head -1` trips pipefail

echo "== toolchain =="
rustc --version
cargo --version
python3 --version
iverilog -V 2>&1 | head -1 || true
verilator --version 2>&1 | head -1 || true
yosys -V 2>&1 | head -1 || true
qemu-system-riscv32 --version 2>&1 | head -1 || true
swim --version 2>/dev/null || echo "swim: missing"
pf --version 2>/dev/null | tail -1 || echo "pf: missing"

echo "== riscv bare-metal target =="
tmp="$(mktemp -d)"
cat > "$tmp/probe.rs" <<'RS'
#![no_std]
#![no_main]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
#[no_mangle]
pub extern "C" fn _start() -> ! {
    unsafe { core::arch::asm!("ebreak") };
    loop {}
}
RS
rustc --target riscv32imac-unknown-none-elf --edition 2021 -O \
      -C panic=abort -C link-arg=-Ttext=0x20000000 \
      -o "$tmp/probe" "$tmp/probe.rs" 2>/dev/null \
  && echo "rustc -> riscv32imac: ok" \
  || echo "rustc -> riscv32imac: FAILED"

echo "== project =="
(cd riscv && swim build >/dev/null) && echo "spade core builds"
./riscv/verify/run.sh 2>&1 | tail -2 || true
rm -rf "$tmp"
