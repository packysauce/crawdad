package require ::quartus::chip_planner
foreach pat {*atom* *loc* *place* *lab* *node*} {
    puts "PAT $pat: [lsort [info commands $pat]]"
}
