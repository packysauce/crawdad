#
# user core constraints
#
# put your clock groups in here as well as any net assignments
#

set_clock_groups -asynchronous \
 -group { bridge_spiclk } \
 -group { clk_74a } \
 -group { clk_74b } \
 -group { ic|mp1|mf_pllbase_inst|altera_pll_i|general[0].gpll~PLL_OUTPUT_COUNTER|divclk } \
 -group { ic|mp1|mf_pllbase_inst|altera_pll_i|general[1].gpll~PLL_OUTPUT_COUNTER|divclk } \
 -group { ic|mp1|mf_pllbase_inst|altera_pll_i|general[2].gpll~PLL_OUTPUT_COUNTER|divclk } \
 -group { ic|mp1|mf_pllbase_inst|altera_pll_i|general[3].gpll~PLL_OUTPUT_COUNTER|divclk } 

# The fetch's address and a store's write enable are never live in the same cycle.
#
# `core.spade` selects the protection file's address from `pc` when it is in `Fetch` and from
# `request_addr` otherwise, and it raises a write enable only in `Issue`
# (`writing = at_issue && is_store`). Those are phases of one enum, so they cannot both be true:
# the timing report's `pc_q -> ... -> ram_block1a0~porta_we_reg` path runs through the address mux
# into a write enable that is held low for its whole duration.
#
# This is a claim about the FSM, not a convenience — and the enum is what makes it true. If a phase
# is ever added where a fetch writes, this line hides a real violation; nothing else in the design
# claims it.
set_false_path -from [get_registers *sp_pc_q*] -to [get_registers *porta_we_reg]

# The rest of the cone is a permission decision reaching a write enable through `valid`, which
# masks it with `at_fetch`. Constraining it needs a `-through` on the matcher's cells; the one
# attempt measured byte-identical, so it was removed rather than shipped as decoration.
#
# The structural fix is to stop `valid` depending on the matcher outside `Fetch` at all — compute
# the fetch's verdict a phase early and register it — and that is a phase, not a constraint.
