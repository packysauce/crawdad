puts "PACKAGES: [package names]"
foreach p [package names] {
    if {[string match ::quartus::* $p]} { puts "QPKG $p" }
}
