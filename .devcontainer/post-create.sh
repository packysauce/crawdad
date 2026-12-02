#!/usr/bin/env bash
# Runs once after the container is created. Keeps work out of the image build so edits here
# are cheap, and verifies the toolchain rather than assuming it.
set -u   # no -e: these are probes, and `iverilog -V | head -1` trips pipefail

echo "== toolchain =="
rustc --version
cargo --version
iverilog -V 2>&1 | head -1 || true
verilator --version 2>&1 | head -1 || true
yosys -V 2>&1 | head -1 || true
# Four separate binaries, not one: `qemu-system-misc` carries aarch64 and both riscv machines, and
# x86-64 needs `qemu-system-x86` beside it. Each line reports a version or MISSING and nothing here
# fails the script — `set -u` and no `-e` is the whole error handling.
for arch in aarch64 riscv32 riscv64 x86_64; do
    bin="qemu-system-$arch"
    ver="$(command -v "$bin" >/dev/null 2>&1 && "$bin" --version 2>/dev/null | head -1)"
    printf '%-22s %s\n' "$bin" "${ver:-MISSING}"
done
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
rustc --target riscv32i-unknown-none-elf --edition 2021 -O \
      -C panic=abort -C link-arg=-Ttext=0x20000000 \
      -o "$tmp/probe" "$tmp/probe.rs" 2>/dev/null \
  && echo "rustc -> riscv32i: ok" \
  || echo "rustc -> riscv32i: FAILED"

# The target being installed is not the same as the kernel building: this is the check that
# would have caught `riscv32i` being left out of the image.
(cd /workspaces/*/ 2>/dev/null && make kernel >/dev/null 2>&1) \
  && echo "make kernel: ok" \
  || echo "make kernel: FAILED (see make tools)"

echo "== what this box can build =="
./platform/tools.sh 2>/dev/null || true

echo "== project =="
(cd riscv && swim build >/dev/null) && echo "spade core builds"
./riscv/verify/run.sh 2>&1 | tail -2 || true
rm -rf "$tmp"
