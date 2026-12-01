`timescale 1ns/1ps
// The core against the simulator: one program, one final register file.
//
// The program and the registers it must end with are the generated exec vectors — the same
// words `tb_exec` puts through the datapath one at a time. Here they go through the whole
// machine: fetch, the register file, decode, execute, write-back and the program counter. So
// this bench can only pass if the core, the generated datapath and `riscv/isa` all agree.
//
// The instruction memory is the bench's, and it has the timing the real bus has: a device
// answers the cycle after it is asked. The core's own output offsets come from core_io.vh,
// because a hand-sliced range is the bug this repo keeps re-learning.
//
// +VERBOSE prints every register check; +TRACEFILE=<path> records them.
`include "../bench/exec_vectors.vh"
`include "../bench/core_io.vh"
`include "trace.vh"

module tb_core;
    reg clk = 0;
    always #1 clk = ~clk;

    reg         rst = 1;
    reg         ready = 0;
    reg  [31:0] rdata = 0;
    reg  [4:0]  dbg_sel = 0;
    wire [CORE_BITS-1:0] out;

    core dut (
        .clk_i(clk),
        .rst_i(rst),
        .ready_i(ready),
        .rdata_i(rdata),
        .dbg_sel_i(dbg_sel),
        .output__(out)
    );

    wire        req_valid = out[CORE_VALID_MSB:CORE_VALID_LSB];
    wire [31:0] req_addr  = out[CORE_ADDR_MSB:CORE_ADDR_LSB];

    reg [31:0] mem [0:255];
    integer i;

    // The bus, as a device with registered answer: asked this cycle, `ready` next cycle.
    always @(posedge clk) begin
        ready <= req_valid && !rst;
        if (req_valid && !rst) rdata <= mem[req_addr[9:2]];
    end

    initial begin
        trace_begin("core");
        for (i = 0; i < 256; i = i + 1) mem[i] = 32'h0000_0013; // addi x0, x0, 0
        for (i = 0; i < EXEC_WORDS; i = i + 1) mem[i] = EXEC_PROGRAM[i];

        // Reset is released on a falling edge, so no clocked block can sample a racing value.
        repeat (4) @(negedge clk);
        rst = 0;
        repeat (3 * EXEC_WORDS + 12) @(posedge clk);

        for (i = 0; i < 32; i = i + 1) begin
            dbg_sel = i;
            #1;
            if (trace_verbose)
                $display("  x%0d = %08x (want %08x)", i, out[CORE_DBG_MSB:CORE_DBG_LSB], EXEC_WANT[i]);
            trace_case("reg", i, 0, out[CORE_DBG_MSB:CORE_DBG_LSB], EXEC_WANT[i]);
        end

        trace_end("the core's register file is the simulator's");
        $finish;
    end
endmodule
