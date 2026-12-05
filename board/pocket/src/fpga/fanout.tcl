project_open ap_core
create_timing_netlist
read_sdc
update_timing_netlist
set out [open output_files/ap_core.fanout.rpt w]
foreach pattern {*pmp_address\[5\]*} {
    foreach_in_collection n [get_nodes -nowarn $pattern] {
        if {[catch {set name [get_object_info $n -name]}]} { continue }
        if {[catch {set fan [get_node_info -fanout $n]}]} { set fan 0 }
        if {[catch {set edges [get_node_info -fanout_edges $n]}]} { set edges {} }
        puts $out "$name\tfans=$fan\tedges=[llength $edges]"
        array unset kind
        foreach e $edges {
            if {[catch {set dst [get_edge_info -dst $e]}]} { continue }
            if {[catch {set dn [get_object_info $dst -name]}]} { continue }
            if {[string match {*LessThan*} $dn]} { set k compare
            } elseif {[string match {*pmp_address*} $dn]} { set k other-dup
            } elseif {[string match {*decide*} $dn]} { set k decide
            } else { set k other }
            if {[info exists kind($k)]} { incr kind($k) } else { set kind($k) 1 }
        }
        foreach k [lsort [array names kind]] { puts $out "  $k\t$kind($k)" }
    }
}
close $out
project_close
