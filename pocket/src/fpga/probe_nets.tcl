package require ::quartus::chip_planner
foreach pat {*net* *conn* *wire* *route* *fanout* *acf*} {
    puts "PAT $pat: [lsort [info commands $pat]]"
}
