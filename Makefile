# One entry point. Every job lives in `soc` (riscv/soc/src/main.rs) — the generator, the gate, the
# builds, the sims — and every target here is a one-line shim onto it. `make` is kept because
# scripts and habits say `make`; the logic does not live here, and putting it back would recreate
# the second front door this exists to remove.
#
# `cargo soc <task>` is the same thing without make (see .cargo/config.toml). `make help` prints
# the real list, from the same table the dispatcher matches.
SHELL := /bin/bash

# The instruction database is an input the build downloads, not a vendored file: fetch it first,
# quietly (the script is idempotent), so every target below works from a fresh clone.
FETCH := riscv/isa/spec/fetch.sh >/dev/null

# Pins the generator's build out of the tree it writes into.
SOC := $(FETCH) && cargo run --quiet --manifest-path riscv/soc/Cargo.toml --


.PHONY: help spec machine report check json board verify bench lint random tools targets roadmap map numbers spans spade spans1 kernel isa graph qemu-test qemu-map qemu-kernel \
	build sim vsim ui vscode bitstream quartus-image pkg clean

# The instruction definitions the ISA is generated from, downloaded once (pinned commit).
# Both documents: the instruction database `soc` and `isa` are built from, and the privileged
# chapter — which is where the `mcause` table and the interrupt priority rule are read from.
spec:          ; @riscv/isa/spec/fetch.sh && riscv/isa/spec/priv.sh && riscv/isa/spec/plic.sh && riscv/soc/spec/dt.sh
help:          ; @$(SOC) help
machine:       ; @$(SOC) machine
report:        ; @$(SOC) report
check:         ; @$(SOC) check
json:          ; @$(SOC) json
board:         ; @$(SOC) board
kernel:        ; @$(SOC) kernel
verify:        ; @$(SOC) verify
bench:         ; @$(SOC) bench
lint:          ; @$(SOC) lint
random:        ; @$(SOC) sweep
tools:         ; @$(SOC) tools
targets:       ; @$(SOC) targets
roadmap:       ; @$(SOC) roadmap
map:           ; @$(SOC) map
graph:         ; @$(SOC) graph
numbers:       ; @$(SOC) measure
spans:         ; @$(SOC) spans
spade:         ; @$(SOC) spade --pull
spans1:        ; @$(SOC) spans --one
isa:           ; @$(SOC) verify isa
build:         ; @$(SOC) build
sim:           ; @$(SOC) sim
vsim:          ; @$(SOC) vsim
ui:            ; @$(SOC) ui
# The one target that is not a `soc` subcommand: it is a separate workspace on the OS side, it
# needs QEMU rather than the fitter, and `soc` is the SoC generator. `cargo test` boots the image
# in QEMU and the image's exit status is the verdict, so there is nothing for `soc` to add.
# Both machines: 32-bit QEMU `virt` and 64-bit `sifive_u`, which is the HiFive Unleashed.
qemu-test:     ; @cd os/qemu-smoke && cargo test && cargo test --target riscv64gc-unknown-none-elf
qemu-map:      ; @$(SOC) qemu map $(or $(M),sifive_u)
# The kernel, booted on the HiFive's machine. Its own link script: the Pocket's windows are symbols
# the generator passes, and `sifive_u` boots from the bottom of RAM at 0x8000_0000.
qemu-kernel:   ; @cd os/kernel && RUSTFLAGS="-C link-arg=-T$$(pwd)/link-hifive.ld" \
                  cargo build --bin hifive --release --target riscv64gc-unknown-none-elf && \
                  QEMU_PASS="kernel: PASS" QEMU_FAIL="kernel: FAIL" QEMU_INPUT="$${QEMU_INPUT:-k}" \
                  ../qemu-smoke/runner.sh sifive_u $$(pwd)/target/riscv64gc-unknown-none-elf/release/hifive
vscode:        ; @$(SOC) vscode
bitstream:     ; @$(SOC) bitstream
quartus-image: ; @$(SOC) quartus-image
pkg:           ; @$(SOC) pkg
clean:         ; @$(SOC) clean
