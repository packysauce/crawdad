# The clock blinky actually runs on. Without this, Quartus reports the design
# against a default period and every slack number it prints is fiction --
# "Timing requirements not met" on an unconstrained design means nothing.
create_clock -name clk_74a -period 13.468 [get_ports clk_74a]
