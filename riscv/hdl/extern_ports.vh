// Generated from the `extern entity` declarations in riscv/src by the `machine` crate.
// Do not edit. A shim writes `module name (`MACRO`);` and keeps its body.

`define PICORV32_CORE_PORTS \
    input clk_i, \
    input resetn_i, \
    output trap_o, \
    output mem_valid_o, \
    output mem_instr_o, \
    input mem_ready_i, \
    output [32-1:0] mem_addr_o, \
    output [32-1:0] mem_wdata_o, \
    output [4-1:0] mem_wstrb_o, \
    input [32-1:0] mem_rdata_i, \
    input irq_i
