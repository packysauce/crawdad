package require ::quartus::chip_planner
project_open ap_core
set fh [open "placement.csv" w]
puts $fh "atom,x,y"
foreach a [get_atoms -type alm] {
    set loc [get_atom_location -atom $a]
    puts $fh "$a,[lindex $loc 0],[lindex $loc 1]"
}
close $fh
project_close
