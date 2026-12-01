// picorv32 with its parameters fixed, and only the ports a bus needs.
//
// The parameterisation is the point: PROGADDR_RESET and STACKADDR come from the machine
// table's idea of where BRAM is, and the optional look-ahead/IRQ plumbing is tied off so
// Spade sees one small entity instead of forty ports.
//
// What this core's trap model is, because it is not the ISA's: a trap lands on the fixed
// PROGADDR_IRQ vector, returns with `retirq`, and masks with the Q registers
// (`getq`/`setq`/`maskirq`) — picorv32's extension, not Zicsr. There is no `mtvec`, no
// `mstatus.MIE`, no `mret` here, and COMPRESSED_ISA is off, so `C` decodes in the ISA table
// and not on this silicon. `docs/ROADMAP.md` records the choice that has to be made before a
// kernel takes its first interrupt.
`include "../hdl/extern_ports.vh"

module picorv32_core (
`PICORV32_CORE_PORTS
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
