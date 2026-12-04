# Where the nets a reader cares about actually go, for `soc map cone`.
#
# `report_timing` says the worst path; it does not say that the same net drives twelve write
# enables, which is the difference between moving a cone and moving a problem. A change that took
# the protection file off the bus path put it on the region bank's write enable instead, and only
# a fit found out. This is the file that would have said so in seconds.
#
# The timing graph is edges: `get_node_info -fanout_edges` gives them, `get_edge_info -dst` names
# where each one lands. Walk from each pattern's nodes with a total budget, so a net that fans out
# to thousands of endpoints cannot run away with the session.
project_open ap_core
create_timing_netlist
read_sdc
update_timing_netlist

set out [open output_files/ap_core.cone.rpt w]
puts $out "kind\tcount"

set budget 15000
set seen [dict create]

proc walk {node depth out_var budget_var seen_var} {
    upvar $out_var rows
    upvar $budget_var budget
    upvar $seen_var seen
    if {$depth > 6 || $budget <= 0} { return }
    if {[catch {set edges [get_node_info -fanout_edges $node]}]} { return }
    foreach e $edges {
        if {$budget <= 0} { return }
        if {[catch {set dst [get_edge_info -dst $e]}]} { continue }
        if {[catch {set name [get_object_info $dst -name]}]} { continue }
        if {[dict exists $seen $name]} { continue }
        dict set seen $name 1
        incr budget -1
        lappend rows $name
        walk $dst [expr {$depth + 1}] rows budget seen
    }
}

foreach pattern {*sp_state_q* *decide* *sp_checked_pc*} {
    set nodes [get_nodes -nowarn $pattern]
    set rows {}
    set per_net $budget
    foreach_in_collection n $nodes {
        walk $n 0 rows per_net seen
        if {$per_net <= 0} { break }
    }
    array unset counts
    foreach name $rows {
        if {[string match {*porta_we*} $name] || [string match {*WRITE_ENABLE*} $name]} {
            set kind write-enable
        } elseif {[string match {*D[0-9]*} $name] || [string match {*datad*} $name]} {
            set kind d-input
        } else {
            set kind other
        }
        if {[info exists counts($kind)]} { incr counts($kind) } else { set counts($kind) 1 }
    }
    foreach kind [array names counts] {
        puts $out "$pattern\t$kind\t$counts($kind)"
    }
    set budget [expr {$budget - (15000 - $per_net)}]
}
close $out
project_close
