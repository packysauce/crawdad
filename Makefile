# One control plane for the whole build. Run `make` to see what exists.
SHELL := /bin/bash

.PHONY: help build verify sim bitstream pkg clean

help:
	@echo "  make build      Spade -> Verilog -> Quartus project sources"
	@echo "  make verify     unit sims: video timing diff + SDRAM timing model"
	@echo "  make sim        whole-core sim (APF + core_top), writes platform/sim/frame.png"
	@echo "  make bitstream  Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r"
	@echo "  make pkg        SD-card zip"
	@echo "  make clean"

build:      ## Spade -> Verilog -> Quartus project sources
	./platform/build.sh

verify:     ## unit sims: video timing diff + SDRAM timing model
	./riscv/verify/run.sh
	./riscv/verify/run_sdram.sh

sim:        ## whole-core sim: APF + core_top, writes platform/sim/frame.png
	./platform/sim/run_pocket.sh

bitstream:  ## Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r
	./platform/quartus.sh

pkg:        ## SD-card zip
	./platform/package.sh

clean:
	rm -rf riscv/build platform/sim/build pkg \
	  platform/pocket/src/fpga/output_files platform/pocket/src/fpga/db
