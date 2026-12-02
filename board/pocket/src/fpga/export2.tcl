if {[catch {package require ::quartus::chip_planner} err]} { puts "NO_PKG: $err"; exit }
puts "HAVE chip_planner"
puts "CMDS: [lsort [info commands ::quartus::chip_planner::*]]"
