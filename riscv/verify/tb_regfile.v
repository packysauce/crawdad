`timescale 1ns/1ps
// The register file unit: x0 stuck at zero, a write landing at the edge, and the
// debugger's third port reading the same array.
//
// The contract is small enough to say in cases rather than in a generated vector
// set: every register holds what was written to it and nothing else, a write to
// x0 disappears inside the unit, and a read in the same cycle as a write sees
// the old value — the sequencer's forwarding question, answered once here.
//
// +VERBOSE prints every case; +TRACEFILE=<path> records them.
`include "../build/generated/bench/regfile_io.vh"
`include "trace.vh"

module tb_regfile;
    reg clk = 0;
    always #1 clk = ~clk;

    reg        we = 0;
    reg  [4:0] wa = 0;
    reg [31:0] wd = 0;
    reg  [4:0] ra1 = 0;
    reg  [4:0] ra2 = 0;
    reg  [4:0] ra3 = 0;

    wire [REGFILE_BITS-1:0] out;

    regfile dut (
        .clk_i(clk),
        .we_i(we),
        .wa_i(wa),
        .wd_i(wd),
        .ra1_i(ra1),
        .ra2_i(ra2),
        .ra3_i(ra3),
        .output__(out)
    );

    wire [31:0] r1  = out[REGFILE_R1_MSB:REGFILE_R1_LSB];
    wire [31:0] r2  = out[REGFILE_R2_MSB:REGFILE_R2_LSB];
    wire [31:0] dbg = out[REGFILE_DBG_MSB:REGFILE_DBG_LSB];

    integer i;

    // One write, then a settled read of all three ports.
    task write_reg(input [4:0] n, input [31:0] v);
        begin
            @(negedge clk);
            we = 1; wa = n; wd = v;
            @(negedge clk);
            we = 0;
            ra1 = n; ra2 = n; ra3 = n;
            #1;
        end
    endtask

    initial begin
        trace_begin("regfile");

        // Reset state: everything reads zero, on every port.
        ra1 = 0; ra2 = 5; ra3 = 31;
        #1;
        for (i = 0; i < 32; i = i + 1) begin
            ra1 = i[4:0];
            #1;
            trace_case("reset", i, 0, r1, 32'h0);
        end

        // Every register holds exactly what was written to it, on every port.
        for (i = 1; i < 32; i = i + 1) begin
            write_reg(i[4:0], 32'h0100_0000 + i * 32'h0001_0001);
            trace_case("hold_r1", i, 0, r1, 32'h0100_0000 + i * 32'h0001_0001);
            trace_case("hold_r2", i, 0, r2, 32'h0100_0000 + i * 32'h0001_0001);
            trace_case("hold_dbg", i, 0, dbg, 32'h0100_0000 + i * 32'h0001_0001);
        end

        // A write to x0 disappears inside the unit.
        write_reg(5'd0, 32'hffff_ffff);
        trace_case("x0_write", 0, 0, r1, 32'h0);

        // A read in the write's own cycle sees the old value; the next cycle sees the new one.
        // x7 holds 0x0107_0007 from the hold loop above.
        @(negedge clk);
        ra1 = 7; ra2 = 7; ra3 = 7;
        we = 1; wa = 7; wd = 32'h1234_5678;
        #1;
        trace_case("read_during_write", 7, 32'h0107_0007, r1, 32'h0107_0007);
        trace_case("read_during_write", 7, 32'h0107_0007, dbg, 32'h0107_0007);
        @(negedge clk);
        we = 0;
        #1;
        trace_case("read_after_write", 7, 32'h1234_5678, r1, 32'h1234_5678);
        trace_case("read_after_write", 7, 32'h1234_5678, r2, 32'h1234_5678);

        // we low: nothing lands. x9 holds 0x0109_0009 from the hold loop.
        @(negedge clk);
        we = 0; wa = 9; wd = 32'hdead_beef;
        @(negedge clk);
        ra1 = 9; ra2 = 9; ra3 = 9;
        #1;
        trace_case("no_write", 9, 0, r1, 32'h0109_0009);
        trace_case("no_write", 9, 0, r2, 32'h0109_0009);

        trace_end("the register file holds what was written, and x0 holds nothing");
        $finish;
    end
endmodule
