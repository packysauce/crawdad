# One control plane for the whole build. Run `make` to see what exists.
SHELL := /bin/bash

.PHONY: help build verify sim bitstream pkg clean

help:
	@echo "  make build      Spade -> Verilog -> Quartus project sources"
	@echo "  make verify     unit sims: video timing diff + SDRAM timing model"
	@echo "  make sim        whole-core sim (APF + core_top), writes sim/frame.png"
	@echo "  make bitstream  Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r"
	@echo "  make pkg        SD-card zip"
	@echo "  make clean"

build:      ## Spade -> Verilog -> Quartus project sources
	./build.sh

verify:     ## unit sims: video timing diff + SDRAM timing model
	./verify/run.sh
	./verify/run_sdram.sh

sim:        ## whole-core sim: APF + core_top, writes sim/frame.png
	./sim/run_pocket.sh

bitstream:  ## Quartus in a container -> .sof -> .rbf -> bitstream.rbf_r
	./quartus.sh

pkg:        ## SD-card zip
	./package.sh

clean:
	rm -rf build sim/build pkg pocket/src/fpga/output_files pocket/src/fpga/db
