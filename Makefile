# One control plane for the whole build. Run `make` to see what exists.
SHELL := /bin/bash

# Host-side crates keep their build out of the tree they write into.
MACHINE := CARGO_TARGET_DIR=riscv/build/machine cargo
MACHINE_CRATE := riscv/machine/Cargo.toml
HAL := CARGO_TARGET_DIR=os/target cargo
HAL_CRATE := os/hal/Cargo.toml
KERNEL_TARGET := riscv32i-unknown-none-elf
KERNEL_CRATE := os/kernel/Cargo.toml
OBJCOPY := $(shell ls $(HOME)/.rustup/toolchains/*/lib/rustlib/*/bin/llvm-objcopy 2>/dev/null | head -1)

.PHONY: help machine kernel report build verify sim vsim ui bitstream pkg clean

help:
	@echo "  make machine    regenerate the machine's views from riscv/machine/src/spec.rs"
	@echo "  make report     regenerate only docs/11-progress.html (reads jj)"
	@echo "  make build      Spade -> Verilog -> Quartus project sources"
	@echo "  make verify     unit sims: HAL seam, machine table, devices, generated bus, video, SDRAM"
	@echo "  make sim        whole-core sim (APF + core_top), writes platform/sim/frame.png"
	@echo "  make vsim       the machine as a C++ model (Verilator); runs the kernel in ms"
	@echo "  make bitstream  Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r"
	@echo "  make pkg        SD-card zip"
	@echo "  make clean"

kernel:     ## build os/kernel to riscv/build/kernel.bin (RV32I, our own _start)
	RUSTFLAGS="-C link-arg=-T$(PWD)/os/kernel/link.ld" \
	  CARGO_TARGET_DIR=os/kernel/target cargo build --release --target $(KERNEL_TARGET) \
	  --manifest-path $(KERNEL_CRATE)
	$(OBJCOPY) -O binary os/kernel/target/$(KERNEL_TARGET)/release/kernel riscv/build/kernel.bin
	@echo "ok: $(shell wc -c < riscv/build/kernel.bin 2>/dev/null) bytes -> riscv/build/kernel.bin"

machine:    ## regenerate the Spade decode, the kernel constants and the docs page
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE)

report:     ## regenerate only the report page (reads jj and the tree, so it moves every commit)
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE) -- --report

build: machine  ## Spade -> Verilog -> Quartus project sources
	./platform/build.sh

# The lib holds the tests; the bin is formatting. Testing the lib alone is also what makes a
# broken table a readable failure instead of the const evaluator's E0080.
verify: kernel  ## unit sims: HAL seam, machine table + wiring, video timing, SDRAM timing
	$(HAL) test --quiet --manifest-path $(HAL_CRATE)
	$(HAL) test --quiet --features clock-trace --manifest-path $(HAL_CRATE)
	$(MACHINE) test --quiet --lib --manifest-path $(MACHINE_CRATE)
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE) -- --check
	$(MACHINE) build --quiet --lib --target $(KERNEL_TARGET) --manifest-path $(MACHINE_CRATE)
	./riscv/verify/run.sh
	./riscv/verify/run_sdram.sh
	./riscv/verify/run_cpu.sh
	./riscv/verify/run_soc.sh
	./riscv/verify/run_bus.sh
	./riscv/verify/run_devices.sh
	./riscv/verify/run_machine.sh

vsim:       ## the machine as a C++ model (Verilator): runs the kernel in milliseconds
	./riscv/vsim/run.sh

sim:        ## whole-core sim: APF + core_top, writes platform/sim/frame.png
	./platform/sim/run_pocket.sh

ui:         ## the window's components, headless: proves the machine view draws (heavy, standalone)
	cd sim/ui && cargo test --lib && cargo test --test screenshot

bitstream:  ## Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r
	./platform/quartus.sh

pkg:        ## SD-card zip
	./platform/package.sh

clean:
	rm -rf riscv/build os/target platform/sim/build pkg \
	  platform/pocket/src/fpga/output_files platform/pocket/src/fpga/db
