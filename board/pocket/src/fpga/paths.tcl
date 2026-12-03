# The worst paths through the fitted netlist, written where `soc map path` reads them.
# Run by `board/quartus.sh` after the fit; a few seconds, because the netlist already exists.
project_open ap_core
create_timing_netlist
read_sdc
update_timing_netlist
report_timing -setup -npaths 20 -detail full_path -file output_files/ap_core.paths.rpt
project_close
