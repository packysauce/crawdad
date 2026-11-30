# One control plane for the whole build. Run `make` to see what exists.
SHELL := /bin/bash

# Host-side crates keep their build out of the tree they write into.
MACHINE := CARGO_TARGET_DIR=riscv/build/machine cargo
MACHINE_CRATE := riscv/machine/Cargo.toml
HAL := CARGO_TARGET_DIR=os/target cargo
HAL_CRATE := os/hal/Cargo.toml
KERNEL_TARGET := riscv32imac-unknown-none-elf

.PHONY: help machine report build verify sim bitstream pkg clean

help:
	@echo "  make machine    regenerate the machine's views from riscv/machine/src/spec.rs"
	@echo "  make report     regenerate only docs/11-progress.html (reads jj)"
	@echo "  make build      Spade -> Verilog -> Quartus project sources"
	@echo "  make verify     unit sims: HAL seam, machine table, devices, generated bus, video, SDRAM"
	@echo "  make sim        whole-core sim (APF + core_top), writes platform/sim/frame.png"
	@echo "  make bitstream  Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r"
	@echo "  make pkg        SD-card zip"
	@echo "  make clean"

machine:    ## regenerate the Spade decode, the kernel constants and the docs page
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE)

report:     ## regenerate only the report page (reads jj and the tree, so it moves every commit)
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE) -- --report

build: machine  ## Spade -> Verilog -> Quartus project sources
	./platform/build.sh

# The lib holds the tests; the bin is formatting. Testing the lib alone is also what makes a
# broken table a readable failure instead of the const evaluator's E0080.
verify:     ## unit sims: HAL seam, machine table + wiring, video timing, SDRAM timing
	$(HAL) test --quiet --manifest-path $(HAL_CRATE)
	$(HAL) test --quiet --features clock-trace --manifest-path $(HAL_CRATE)
	$(MACHINE) test --quiet --lib --manifest-path $(MACHINE_CRATE)
	$(MACHINE) run --quiet --manifest-path $(MACHINE_CRATE) -- --check
	$(MACHINE) build --quiet --lib --target $(KERNEL_TARGET) --manifest-path $(MACHINE_CRATE)
	rustc --edition 2021 --crate-type lib --emit=metadata -o riscv/build/machine.rmeta os/src/machine.rs
	./riscv/verify/run.sh
	./riscv/verify/run_sdram.sh
	./riscv/verify/run_cpu.sh
	./riscv/verify/run_soc.sh
	./riscv/verify/run_bus.sh
	./riscv/verify/run_devices.sh
	./riscv/verify/run_machine.sh

sim:        ## whole-core sim: APF + core_top, writes platform/sim/frame.png
	./platform/sim/run_pocket.sh

bitstream:  ## Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r
	./platform/quartus.sh

pkg:        ## SD-card zip
	./platform/package.sh

clean:
	rm -rf riscv/build os/target platform/sim/build pkg \
	  platform/pocket/src/fpga/output_files platform/pocket/src/fpga/db
