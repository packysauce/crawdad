package require ::quartus::chip_planner
project_open ap_core
read_netlist
set fh [open "nodes.csv" w]
puts $fh "type,name,loc"
foreach t {lcell io ram pll} {
    foreach_in_collection node [get_nodes -type $t] {
        set nm ""
        set loc ""
        catch {set nm [get_node_info -node $node -info "Very Short Node Name"]}
        catch {set loc [get_node_info -node $node -info "Location String"]}
        puts $fh "$t,$nm,$loc"
    }
}
close $fh
puts "DONE"
project_close
