# Every register's site, for `soc map occupancy` — the whole device, not just one path.
#
# `report_timing` answers "why is this path slow"; it cannot answer "where is the design". This
# can: one line per flop, two seconds, and the fitter already knows. Run by `board/quartus.sh`
# after the fit.
project_open ap_core
create_timing_netlist
read_sdc
update_timing_netlist
set out [open output_files/ap_core.placement.rpt w]
puts $out "site\tname"
foreach_in_collection r [get_registers -nowarn *] {
    set name [get_object_info $r -name]
    if {[catch {set node [get_nodes -nowarn $name]}]} { continue }
    if {[get_collection_size $node] == 0} { continue }
    if {[catch {set site [get_node_info -location $node]}]} { continue }
    puts $out "$site\t$name"
}
close $out
project_close
