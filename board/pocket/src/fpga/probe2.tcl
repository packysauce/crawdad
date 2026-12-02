puts "BIN: [info nameofexecutable]"
foreach pkg [package names] {
    if {[string match ::quartus::* $pkg]} {
        set hits {}
        foreach c [info commands ${pkg}::*] {
            if {[regexp -nocase {atom|loc|place|node|lab} [namespace tail $c]]} { lappend hits [namespace tail $c] }
        }
        if {[llength $hits]} { puts "PKG $pkg -> $hits" }
    }
}
