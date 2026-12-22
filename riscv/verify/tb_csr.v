`timescale 1ns/1ps
// The CSR file unit against the isa crate's own Csrs model.
//
// The vectors are generated (csr_vectors.vh): each row is one cycle's ask of the file, and
// the expected old value, combine, and post-edge state come from running the same program
// through `isa::Csrs` — the model the simulator's trap entry itself uses. The `mstatus`
// transitions the unit calls are printed from that same model (core_mstatus.spade), so this
// bench is the check that the printing and the model agree, cycle by cycle.
//
// +VERBOSE prints every case; +TRACEFILE=<path> records them.
`include "../build/generated/bench/csr_vectors.vh"
`include "../build/generated/bench/csr_io.vh"
`include "trace.vh"

module tb_csr;
    // Slower than the other benches on purpose: a trap held across two clocking edges would
    // enter twice, and the second entry closes the enable the first one saved. At 10 ns a
    // cycle every wait in the loop lands unambiguously on its own edge, so each row is clocked
    // exactly once — the way the sequencer pulses `trap_now`.
    reg clk = 0;
    always #5 clk = ~clk;

    reg         rst = 1;
    reg [CSRIN_BITS-1:0] ask = 0;

    wire [CSRFILE_BITS-1:0] out;

    csr_file dut (
        .clk_i(clk),
        .rst_i(rst),
        .i_i(ask),
        .output__(out)
    );

    wire [31:0] mstatus  = out[CSRFILE_MSTATUS_MSB:CSRFILE_MSTATUS_LSB];
    wire [31:0] mie      = out[CSRFILE_MIE_MSB:CSRFILE_MIE_LSB];
    wire [31:0] mtvec    = out[CSRFILE_MTVEC_MSB:CSRFILE_MTVEC_LSB];
    wire [31:0] mscratch = out[CSRFILE_MSCRATCH_MSB:CSRFILE_MSCRATCH_LSB];
    wire [31:0] mepc     = out[CSRFILE_MEPC_MSB:CSRFILE_MEPC_LSB];
    wire [31:0] mcause   = out[CSRFILE_MCAUSE_MSB:CSRFILE_MCAUSE_LSB];
    wire [31:0] mtval    = out[CSRFILE_MTVAL_MSB:CSRFILE_MTVAL_LSB];
    wire [31:0] old      = out[CSRFILE_OLD_MSB:CSRFILE_OLD_LSB];
    wire        known    = out[CSRFILE_KNOWN_MSB];
    wire [31:0] combined = out[CSRFILE_NEW_MSB:CSRFILE_NEW_LSB];

    integer i;

    initial begin
        trace_begin("csr");

        // Reset: the file starts at zero, and says so.
        repeat (2) @(negedge clk);
        rst = 0;
        #1;
        trace_case("reset_mstatus", 0, 0, mstatus, 32'h0);

        for (i = 0; i < CSR_ROWS; i = i + 1) begin
            @(negedge clk);
            ask[CSRIN_OP_MSB:CSRIN_OP_LSB]         = CSR_OP[i];
            ask[CSRIN_ADDR_MSB:CSRIN_ADDR_LSB]     = CSR_ADDR[i];
            ask[CSRIN_SRC_MSB:CSRIN_SRC_LSB]       = CSR_SRC[i];
            // NB: a bit-select of a localparam array element reads as zero in iverilog, so the
            // single-bit fields are driven by comparing the whole word.
            ask[CSRIN_WE_MSB]                       = CSR_WE[i] != 32'h0;
            ask[CSRIN_TRAP_NOW_MSB]                 = CSR_TRAP[i] != 32'h0;
            ask[CSRIN_CAUSE_MSB:CSRIN_CAUSE_LSB]   = CSR_CAUSE[i];
            ask[CSRIN_TVAL_MSB:CSRIN_TVAL_LSB]     = CSR_TVAL[i];
            ask[CSRIN_EPC_MSB:CSRIN_EPC_LSB]       = CSR_EPC[i];
            ask[CSRIN_MRET_MSB]                     = CSR_MRET[i] != 32'h0;
            ask[CSRIN_MIP_MSB:CSRIN_MIP_LSB]       = CSR_MIP[i];
            ask[CSRIN_PMP_KNOWN_MSB]                = CSR_PMPK[i] != 32'h0;
            ask[CSRIN_PMP_VALUE_MSB:CSRIN_PMP_VALUE_LSB] = CSR_PMPV[i];
            #1;
            // Before the edge: what the file reads, whether it knows the address, and what the
            // instruction's combine of the two would write.
            trace_case("old", CSR_ADDR[i], CSR_SRC[i], old, CSR_OLD[i]);
            trace_case("known", CSR_ADDR[i], 0, {31'h0, known}, CSR_KNOWN[i]);
            trace_case("combine", CSR_ADDR[i], CSR_SRC[i], combined, CSR_NEW[i]);
            // Exactly one clocking edge per row: a trap held for two edges would enter twice,
            // and the second entry closes the enable the first one saved. The sequencer pulses
            // `trap_now` for one cycle, so the bench does too.
            @(posedge clk);
            #1;
            trace_case("mstatus", i, CSR_ADDR[i], mstatus, CSR_AFTER_MSTATUS[i]);
            trace_case("mie", i, CSR_ADDR[i], mie, CSR_AFTER_MIE[i]);
            trace_case("mtvec", i, CSR_ADDR[i], mtvec, CSR_AFTER_MTVEC[i]);
            trace_case("mscratch", i, CSR_ADDR[i], mscratch, CSR_AFTER_MSCRATCH[i]);
            trace_case("mepc", i, CSR_ADDR[i], mepc, CSR_AFTER_MEPC[i]);
            trace_case("mcause", i, CSR_ADDR[i], mcause, CSR_AFTER_MCAUSE[i]);
            trace_case("mtval", i, CSR_ADDR[i], mtval, CSR_AFTER_MTVAL[i]);
        end

        trace_end("the CSR file agrees with the isa crate's own model");
        $finish;
    end
endmodule
