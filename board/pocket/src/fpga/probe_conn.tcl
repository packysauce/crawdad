package require ::quartus::chip_planner
project_open ap_core
read_netlist
set n 0
foreach_in_collection node [get_nodes -type lcell] {
    incr n
    if {$n > 3} break
    set nm [get_node_info -node $node -info "Very Short Node Name"]
    set id [get_node_info -node $node -info "My Node's Id"]
    set fan [get_node_info -node $node -info "Number of Fanout"]
    puts "NODE $nm id=$id fanout=$fan"
    for {set i 0} {$i < 3} {incr i} {
        set src ""
        set pi ""
        catch {set src [get_node_info -node $node -gen_id $i -info "Input Port Source Atom Id"]}
        catch {set pi [get_node_info -node $node -gen_id $i -info "Port Index"]}
        puts "   gen $i -> src=$src port=$pi"
    }
}
project_close
