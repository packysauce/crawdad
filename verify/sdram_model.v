`timescale 1ns/1ps
// Behavioural model of an AS4C32M16MSA-class mobile SDRAM, with timing checks.
//
// Not a datasheet-accurate simulator: the array is deliberately small (4 banks x 32 rows x
// 64 columns) and high addresses alias, so the testbench stays fast. What IS enforced is the
// timing contract: tRCD, tRP, tRAS, tRC, tRFC, tMRD and the refresh interval. A controller
// that violates them shows up here instead of as a hang on hardware.
//
// Command decode (active low, cs_n must be low):
//   ACT 0,1,1   RD 1,0,1   WR 1,0,0   PRE 0,1,0   REF 0,0,1   MRS 0,0,0   NOP 1,1,1
module sdram_model (
    clk, cke, cs_n, ras_n, cas_n, we_n, addr, ba, dqm, dq_in, dq_out, dq_oe
);
    input  wire        clk;
    input  wire        cke;
    input  wire        cs_n;
    input  wire        ras_n;
    input  wire        cas_n;
    input  wire        we_n;
    input  wire [12:0] addr;
    input  wire [1:0]  ba;
    input  wire [1:0]  dqm;
    input  wire [15:0] dq_in;
    output reg  [15:0] dq_out;
    output reg         dq_oe;

    parameter T_RCD  = 2;
    parameter T_RP   = 2;
    parameter T_RAS  = 5;
    parameter T_RC   = 6;
    parameter T_RFC  = 8;
    parameter T_MRD  = 2;
    parameter T_CL   = 3;
    parameter T_REFI = 780;

    localparam BANKS   = 4;
    localparam ROWS    = 32;
    localparam COLS    = 64;
    localparam ROWBITS = 5;
    localparam COLBITS = 6;

    reg [15:0] mem [0:BANKS*ROWS*COLS-1];

    integer cyc = 0;
    integer violations = 0;
    integer reads = 0;
    integer writes = 0;

    integer last_act [0:3];
    integer last_pre [0:3];
    integer last_ref = -100000;
    integer last_mrs = -100000;
    reg     row_open [0:3];
    reg [12:0] open_row [0:3];

    wire cmd_valid = cke && !cs_n;
    wire do_act = cmd_valid && !ras_n &&  cas_n &&  we_n;
    wire do_rd  = cmd_valid &&  ras_n && !cas_n &&  we_n;
    wire do_wr  = cmd_valid &&  ras_n && !cas_n && !we_n;
    wire do_pre = cmd_valid && !ras_n &&  cas_n && !we_n;
    wire do_ref = cmd_valid && !ras_n && !cas_n &&  we_n;
    wire do_mrs = cmd_valid && !ras_n && !cas_n && !we_n;

    integer rrow, rcol, widx, i;
    reg [15:0] rd_pipe [0:8];
    integer    rd_cycle [0:8];
    integer    rd_count = 0;

    initial begin
        for (i = 0; i < 4; i = i + 1) begin
            last_act[i] = -100000;
            last_pre[i] = -100000;
            row_open[i] = 1'b0;
            open_row[i] = 0;
        end
        for (i = 0; i < BANKS*ROWS*COLS; i = i + 1) mem[i] = 16'h0000;
        for (i = 0; i < 9; i = i + 1) rd_cycle[i] = -1;
        dq_oe = 1'b0;
        dq_out = 16'h0000;
    end

    task violation;
        input [255:0] what;
        begin
            violations = violations + 1;
            if (violations <= 10)
                $display("TIMING VIOLATION t=%0t cycle=%0d: %0s", $time, cyc, what);
        end
    endtask

    always @(posedge clk) begin
        cyc = cyc + 1;

        dq_oe = 1'b0;
        for (i = 0; i < 9; i = i + 1)
            if (rd_cycle[i] == cyc) begin
                dq_out = rd_pipe[i];
                dq_oe = 1'b1;
            end

        if (cmd_valid) begin
            if (do_act) begin
                rrow = addr[ROWBITS-1:0];
                if (row_open[ba]) violation("ACT while a row is open in that bank");
                if (cyc - last_act[ba] < T_RC)  violation("ACT before tRC");
                if (cyc - last_pre[ba] < T_RP)  violation("ACT before tRP");
                if (cyc - last_ref     < T_RFC) violation("ACT before tRFC");
                if (cyc - last_mrs     < T_MRD) violation("ACT before tMRD");
                last_act[ba] = cyc;
                row_open[ba] = 1'b1;
                open_row[ba] = rrow;
            end

            if (do_rd || do_wr) begin
                if (!row_open[ba]) violation("RD/WR with no open row");
                if (cyc - last_act[ba] < T_RCD) violation("RD/WR before tRCD");
                rcol = addr[COLBITS-1:0];
                widx = ba * (ROWS*COLS) + open_row[ba][ROWBITS-1:0] * COLS + rcol;
                if (do_wr) begin
                    writes = writes + 1;
                    if (!dqm[0]) mem[widx][7:0]  = dq_in[7:0];
                    if (!dqm[1]) mem[widx][15:8] = dq_in[15:8];
                end else begin
                    reads = reads + 1;
                    rd_pipe[rd_count % 9]  = mem[widx];
                    rd_cycle[rd_count % 9] = cyc + T_CL;
                    rd_count = rd_count + 1;
                end
            end

            if (do_pre) begin
                if (cyc - last_act[ba] < T_RAS) violation("PRE before tRAS");
                last_pre[ba] = cyc;
                row_open[ba] = 1'b0;
            end

            if (do_ref) begin
                last_ref = cyc;
                for (i = 0; i < 4; i = i + 1) row_open[i] = 1'b0;
            end

            if (do_mrs) last_mrs = cyc;
        end

        if ((last_ref > 0) && (cyc - last_ref > T_REFI)) violation("refresh interval exceeded");
    end

    task report;
        begin
            $display("  model: %0d reads, %0d writes, %0d timing violations", reads, writes, violations);
        end
    endtask
endmodule
