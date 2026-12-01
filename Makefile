# One control plane for the whole build. Run `make` to see what exists.
SHELL := /bin/bash

# Host-side crates keep their build out of the tree they write into.
SOC := CARGO_TARGET_DIR=riscv/build/soc cargo
ISA := CARGO_TARGET_DIR=riscv/build/isa cargo
ISA_CRATE := riscv/isa/Cargo.toml
SOC_CRATE := riscv/soc/Cargo.toml
HAL := CARGO_TARGET_DIR=os/target cargo
HAL_CRATE := os/hal/Cargo.toml
KERNEL_TARGET := riscv32i-unknown-none-elf
KERNEL_CRATE := os/kernel/Cargo.toml
# `llvm-objcopy` comes from whichever toolchain has `llvm-tools-preview`, which is not necessarily
# the default one — and `~/.rustup` is not where it lives when RUSTUP_HOME points elsewhere, which
# is every container. The sysroot first, then any installed toolchain, then PATH.
SYSROOT := $(shell rustc --print sysroot 2>/dev/null)
RUSTUP ?= $(if $(RUSTUP_HOME),$(RUSTUP_HOME),$(HOME)/.rustup)
OBJCOPY := $(firstword \
  $(wildcard $(SYSROOT)/lib/rustlib/*/bin/llvm-objcopy) \
  $(wildcard $(RUSTUP)/toolchains/*/lib/rustlib/*/bin/llvm-objcopy) \
  $(shell command -v llvm-objcopy 2>/dev/null))

.PHONY: help machine kernel isa report build verify sim vsim ui bitstream quartus-image quartus-image tools pkg clean

help:
	@echo "  make machine    regenerate the SoC views from riscv/soc/src/spec.rs"
	@echo "  make report     regenerate only docs/11-progress.html (counts files on disk)"
	@echo "  make build      Spade -> Verilog -> Quartus project sources"
	@echo "  make verify     unit sims: HAL seam, SoC layout, devices, generated bus, the core, video, SDRAM"
	@echo "  make sim        whole-core sim (APF + core_top), writes platform/sim/frame.png"
	@echo "  make vsim       the machine as a C++ model (Verilator); runs the kernel in ms"
	@echo "  make bitstream  Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r"
	@echo "  make lint       verilator + yosys on the generated Verilog: latches, drivers, widths"
	@echo "  make random     constrained-random programs, each against the simulator"
	@echo "  make tools      what this box can build, and with which tool"
	@echo "  make pkg        SD-card zip"
	@echo "  make clean"

kernel:     ## build os/kernel to riscv/build/kernel.bin (RV32I, our own _start)
	@test -n "$(OBJCOPY)" || { echo "error: llvm-objcopy not found (rustup component add llvm-tools-preview)" >&2; exit 1; }
	RUSTFLAGS="-C link-arg=-T$(PWD)/os/kernel/link.ld" \
	  CARGO_TARGET_DIR=os/kernel/target cargo build --release --target $(KERNEL_TARGET) \
	  --manifest-path $(KERNEL_CRATE)
	$(OBJCOPY) -O binary os/kernel/target/$(KERNEL_TARGET)/release/kernel riscv/build/kernel.bin
	@echo "ok: $(shell wc -c < riscv/build/kernel.bin 2>/dev/null) bytes -> riscv/build/kernel.bin"

machine:    ## regenerate the Spade decode, the kernel constants and the docs page
	$(SOC) run --quiet --manifest-path $(SOC_CRATE)

report:     ## regenerate only the report page (it counts files, so it moves with the tree)
	$(SOC) run --quiet --manifest-path $(SOC_CRATE) -- --report

build: machine  ## Spade -> Verilog -> Quartus project sources
	./platform/build.sh

# The lib holds the tests; the bin is formatting. Testing the lib alone is also what makes a
# broken table a readable failure instead of the const evaluator's E0080.
isa:        ## the ISA table, decoder and simulator: unit tests
	$(ISA) test --quiet --manifest-path $(ISA_CRATE)

verify: kernel  ## unit sims: HAL seam, machine table + wiring, video timing, SDRAM timing
	$(ISA) test --quiet --manifest-path $(ISA_CRATE)
	$(HAL) test --quiet --manifest-path $(HAL_CRATE)
	$(HAL) test --quiet --features clock-trace --manifest-path $(HAL_CRATE)
	$(SOC) test --quiet --lib --bins --manifest-path $(SOC_CRATE)
	$(SOC) run --quiet --manifest-path $(SOC_CRATE) -- --check
	$(SOC) build --quiet --lib --no-default-features --target $(KERNEL_TARGET) --manifest-path $(SOC_CRATE)
	./riscv/verify/run.sh
	./riscv/verify/run_sdram.sh
	./riscv/verify/lint.sh
	./riscv/verify/run_isa.sh
	./riscv/verify/run_core.sh
	SEEDS=24 OPS=32 ./riscv/verify/run_random.sh
	./riscv/verify/run_alu.sh
	./riscv/verify/run_exec.sh
	./riscv/verify/run_soc.sh
	./riscv/verify/run_bus.sh
	./riscv/verify/run_devices.sh
	./riscv/verify/run_decode.sh

lint:       ## verilator + yosys on the generated Verilog: latches, drivers, widths
	./riscv/verify/lint.sh

random:     ## constrained-random programs, each against the simulator (SEEDS=, OPS=)
	./riscv/verify/run_random.sh

vsim:       ## the machine as a C++ model (Verilator): runs the kernel in milliseconds
	./riscv/vsim/run.sh

sim:        ## whole-core sim: APF + core_top, writes platform/sim/frame.png
	./platform/sim/run_pocket.sh

ui:         ## the window's components, headless: proves the machine view draws (heavy, standalone)
	cd sim/ui && cargo test --lib && cargo test --test theme && cargo test --test screenshot

vscode:     ## the extension: compile, check the manifest, drive the debugger, render the windows
	cd sim/vscode && node scripts/native.mjs && npx tsc -p tsconfig.json && npx tsc -p tsconfig.app.json \
	  && npx tsc -p tsconfig.ir.json \
	  && node scripts/check.mjs && node scripts/activate.mjs \
	  && cargo build --quiet --manifest-path ../dap/Cargo.toml && node scripts/dap-check.mjs \
	  && node scripts/preview.mjs --dark

tools:      ## what this box can build, and with which tool
	./platform/tools.sh

bitstream:  ## Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r
	./platform/quartus.sh

quartus-image: ## fetch the Quartus container (about 19 GB, once)
	"$${QUARTUS_RUNTIME:-docker}" pull "$${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"

pkg:        ## SD-card zip
	./platform/package.sh

clean:
	rm -rf riscv/build os/target platform/sim/build pkg \
	  platform/pocket/src/fpga/output_files platform/pocket/src/fpga/db
