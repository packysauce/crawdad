`timescale 1ns/1ps
// The RVFI unit: the retirement record, and the order that counts it.
//
// The contract is registration discipline rather than arithmetic — `rvfi_valid` is a pulse,
// `rvfi_order` counts pulses and nothing else, and the snapshot a pulse carries is the one the
// formal checks read. The cases are hand-driven for that reason: three retirements with
// distinct facts, idle cycles between them, and the count checked after each.
//
// +VERBOSE prints every case; +TRACEFILE=<path> records them.
`include "../build/generated/bench/rvfi_io.vh"
`include "trace.vh"

module tb_rvfi;
    // 10 ns, as tb_csr: every wait in the loop lands on its own edge, so a pulse held across
    // two edges cannot double-count the order.
    reg clk = 0;
    always #5 clk = ~clk;

    reg rst = 1;
    reg [RVFIIN_BITS-1:0] ask = 0;

    wire [RVFI_BITS-1:0] out;

    rvfi dut (
        .clk_i(clk),
        .rst_i(rst),
        .i_i(ask),
        .output__(out)
    );

    wire        valid      = out[RVFI_VALID_MSB];
    wire [31:0] order      = out[RVFI_ORDER_MSB:RVFI_ORDER_LSB];
    wire [31:0] insn       = out[RVFI_INSN_MSB:RVFI_INSN_LSB];
    wire        trap       = out[RVFI_TRAP_MSB];
    wire        halt       = out[RVFI_HALT_MSB];
    wire        intr       = out[RVFI_INTR_MSB];
    wire [31:0] pc_rdata   = out[RVFI_PC_RDATA_MSB:RVFI_PC_RDATA_LSB];
    wire [31:0] pc_wdata   = out[RVFI_PC_WDATA_MSB:RVFI_PC_WDATA_LSB];
    wire [4:0]  rs1_addr   = out[RVFI_RS1_ADDR_MSB:RVFI_RS1_ADDR_LSB];
    wire [4:0]  rs2_addr   = out[RVFI_RS2_ADDR_MSB:RVFI_RS2_ADDR_LSB];
    wire [31:0] rs1_rdata  = out[RVFI_RS1_RDATA_MSB:RVFI_RS1_RDATA_LSB];
    wire [31:0] rs2_rdata  = out[RVFI_RS2_RDATA_MSB:RVFI_RS2_RDATA_LSB];
    wire [4:0]  rd_addr    = out[RVFI_RD_ADDR_MSB:RVFI_RD_ADDR_LSB];
    wire [31:0] rd_wdata   = out[RVFI_RD_WDATA_MSB:RVFI_RD_WDATA_LSB];
    wire [31:0] mem_addr   = out[RVFI_MEM_ADDR_MSB:RVFI_MEM_ADDR_LSB];
    wire [3:0]  mem_rmask  = out[RVFI_MEM_RMASK_MSB:RVFI_MEM_RMASK_LSB];
    wire [3:0]  mem_wmask  = out[RVFI_MEM_WMASK_MSB:RVFI_MEM_WMASK_LSB];
    wire [31:0] mem_rdata  = out[RVFI_MEM_RDATA_MSB:RVFI_MEM_RDATA_LSB];
    wire [31:0] mem_wdata  = out[RVFI_MEM_WDATA_MSB:RVFI_MEM_WDATA_LSB];

    integer i;

    // One retirement: drive the facts, let exactly one edge clock them, then read the record.
    task retire(
        input [31:0] word,
        input [31:0] at_pc,
        input [31:0] to_pc,
        input [31:0] value
    );
        begin
            @(negedge clk);
            ask[RVFIIN_VALID_MSB] = 1'b1;
            ask[RVFIIN_INSN_MSB:RVFIIN_INSN_LSB] = word;
            ask[RVFIIN_PC_RDATA_MSB:RVFIIN_PC_RDATA_LSB] = at_pc;
            ask[RVFIIN_PC_WDATA_MSB:RVFIIN_PC_WDATA_LSB] = to_pc;
            ask[RVFIIN_RD_WDATA_MSB:RVFIIN_RD_WDATA_LSB] = value;
            @(posedge clk);
            #1;
            ask[RVFIIN_VALID_MSB] = 1'b0;
        end
    endtask

    // An idle cycle: nothing retires.
    task idle;
        begin
            @(negedge clk);
            @(posedge clk);
            #1;
        end
    endtask

    initial begin
        trace_begin("rvfi");

        repeat (2) @(negedge clk);
        rst = 0;
        #1;
        trace_case("reset_valid", 0, 0, {31'h0, valid}, 32'h0);
        trace_case("reset_order", 0, 0, order, 32'h0);

        // Three retirements, each with its own facts, idles between them.
        retire(32'h0000_0093, 32'h0000_0000, 32'h0000_0004, 32'h0000_0040);
        trace_case("first_valid", 0, 0, {31'h0, valid}, 32'h1);
        trace_case("first_order", 0, 0, order, 32'h0);
        trace_case("first_insn", 0, 0, insn, 32'h0000_0093);
        trace_case("first_pc", 0, 0, pc_rdata, 32'h0000_0000);
        trace_case("first_next", 0, 0, pc_wdata, 32'h0000_0004);
        trace_case("first_rd", 0, 0, {27'h0, rd_addr}, 32'h0);
        trace_case("first_value", 0, 0, rd_wdata, 32'h0000_0040);
        trace_case("first_trap", 0, 0, {31'h0, trap}, 32'h0);
        trace_case("first_halt", 0, 0, {31'h0, halt}, 32'h0);
        trace_case("first_intr", 0, 0, {31'h0, intr}, 32'h0);
        trace_case("first_rmask", 0, 0, {28'h0, mem_rmask}, 32'h0);
        trace_case("first_wmask", 0, 0, {28'h0, mem_wmask}, 32'h0);

        idle;
        trace_case("idle_valid", 0, 0, {31'h0, valid}, 32'h0);

        retire(32'h0000_4103, 32'h0000_0004, 32'h0000_0008, 32'hdead_beef);
        trace_case("second_valid", 0, 0, {31'h0, valid}, 32'h1);
        trace_case("second_order", 0, 0, order, 32'h1);
        trace_case("second_insn", 0, 0, insn, 32'h0000_4103);
        trace_case("second_value", 0, 0, rd_wdata, 32'hdead_beef);

        idle;
        idle;
        trace_case("idle2_valid", 0, 0, {31'h0, valid}, 32'h0);
        trace_case("idle2_order", 0, 0, order, 32'h2);

        retire(32'h0000_006f, 32'h0000_0008, 32'h0000_0008, 32'h0);
        trace_case("third_valid", 0, 0, {31'h0, valid}, 32'h1);
        trace_case("third_order", 0, 0, order, 32'h2);
        trace_case("third_insn", 0, 0, insn, 32'h0000_006f);

        trace_end("the retirement record counts what retired, and nothing else");
        $finish;
    end
endmodule
