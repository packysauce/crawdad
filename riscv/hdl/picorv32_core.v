// picorv32 with its parameters fixed, and only the ports a bus needs.
//
// The parameterisation is the point: PROGADDR_RESET and STACKADDR come from the machine
// table's idea of where BRAM is, and the optional look-ahead/IRQ plumbing is tied off so
// Spade sees one small entity instead of forty ports.
// Port names carry Spade's `_i`/`_o` convention: an extern entity maps inputs to
// `<name>_i` and outputs to `<name>_o`.
module picorv32_core (
    input  clk_i,
    input  resetn_i,
    output trap_o,

    output        mem_valid_o,
    output        mem_instr_o,
    input         mem_ready_i,
    output [31:0] mem_addr_o,
    output [31:0] mem_wdata_o,
    output [ 3:0] mem_wstrb_o,
    input  [31:0] mem_rdata_i,

    input  irq_i
);
    picorv32 #(
        .ENABLE_COUNTERS(1),
        .ENABLE_COUNTERS64(0),
        .ENABLE_IRQ(1),
        .ENABLE_IRQ_TIMER(0),
        .COMPRESSED_ISA(0),
        .CATCH_MISALIGN(1),
        .CATCH_ILLINSN(1),
        .PROGADDR_RESET(32'h0000_0000),
        .PROGADDR_IRQ(32'h0000_0010),
        .STACKADDR(32'h0000_3FF0)
    ) cpu (
        .clk(clk_i),
        .resetn(resetn_i),
        .trap(trap_o),
        .mem_valid(mem_valid_o),
        .mem_instr(mem_instr_o),
        .mem_ready(mem_ready_i),
        .mem_addr(mem_addr_o),
        .mem_wdata(mem_wdata_o),
        .mem_wstrb(mem_wstrb_o),
        .mem_rdata(mem_rdata_i),
        .mem_la_read(),
        .mem_la_write(),
        .mem_la_addr(),
        .mem_la_wdata(),
        .mem_la_wstrb(),
        .pcpi_valid(),
        .pcpi_insn(),
        .pcpi_rs1(),
        .pcpi_rs2(),
        .pcpi_wr(1'b0),
        .pcpi_rd(32'b0),
        .pcpi_wait(1'b0),
        .pcpi_ready(1'b0),
        .irq({31'b0, irq_i}),
        .eoi(),
        .trace_valid(),
        .trace_data()
    );
endmodule
