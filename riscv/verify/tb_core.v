`timescale 1ns/1ps
// The core against the simulator: one program with memory in it, one final state.
//
// The program, the registers it must end with and the words it must have stored all come from
// `riscv/isa` (core_vectors.vh), so this bench can only pass if the core, the generated
// datapath and the simulator agree — about fetch, about the register file, about which byte
// lane a load reads from, and about what a store leaves behind.
//
// The memory is the bench's, and it answers the cycle after it is asked, like the real bus.
// The core's output offsets come from core_io.vh, because a hand-sliced range is the bug this
// repo keeps re-learning.
//
// +VERBOSE prints every register and memory check; +TRACEFILE=<path> records them.
`include "../build/generated/bench/core_vectors.vh"
`include "../build/generated/bench/core_io.vh"
`include "trace.vh"

module tb_core;
    reg clk = 0;
    always #1 clk = ~clk;

    reg         rst = 1;
    reg         ready = 0;
    reg  [31:0] rdata = 0;
    reg  [4:0]  dbg_sel = 0;
    // The timer's level, held high for the whole run: the program arms `mie` when it wants it,
    // exactly as it would with a device that is always asserting.
    // The bus hands the core a *mask*, one bit per `mcause`: bit 7 is the machine timer.
    reg  [31:0] irq = 32'h80;
    wire [CORE_BITS-1:0] out;

    core dut (
        .clk_i(clk),
        .rst_i(rst),
        .ready_i(ready),
        .rdata_i(rdata),
        .irq_i(irq),
        .dbg_sel_i(dbg_sel),
        .output__(out)
    );

    wire        req_valid = out[CORE_VALID_MSB:CORE_VALID_LSB];
    wire        req_write = out[CORE_WRITE_MSB:CORE_WRITE_LSB];
    wire [31:0] req_addr  = out[CORE_ADDR_MSB:CORE_ADDR_LSB];
    wire [31:0] req_wdata = out[CORE_WDATA_MSB:CORE_WDATA_LSB];
    wire [3:0]  req_strb  = out[CORE_STRB_MSB:CORE_STRB_LSB];
    wire [31:0] pc        = out[CORE_PC_MSB:CORE_PC_LSB];

    // Sixteen kilobytes, like the BRAM the machine actually has: the program stores at 0x400,
    // and a smaller array would alias the data onto the code.
    reg [31:0] mem [0:1023];
    integer i;
    integer b;
    integer cycles;
    integer past;
    integer drained;  // the strobe lane, in its own loop so it cannot clobber the checks

    // The bus, as a device with a registered answer: asked this cycle, `ready` the next.
    always @(posedge clk) begin
        ready <= req_valid && !rst;
        if (req_valid && !rst) begin
            rdata <= mem[req_addr[11:2]];
            // Byte strobes land in the word the address names; the array is word-indexed.
            if (req_write) begin
                for (b = 0; b < 4; b = b + 1)
                    if (req_strb[b]) mem[req_addr[11:2]][b*8 +: 8] <= req_wdata[b*8 +: 8];
            end
        end
    end

    initial begin
        trace_begin("core");
        // Past the program the memory holds `jal x0, 0`: an instruction that does nothing and
        // goes nowhere. A core that fetches one word further than the bench expected then spins
        // instead of taking an illegal-instruction trap and landing in the handler, which would
        // change the state being compared. The data window the bench compares is below this and
        // the program writes all of it.
        for (i = 0; i < 1024; i = i + 1) mem[i] = 32'h0;
        for (i = CORE_WORDS; i < CORE_DATA[11:2]; i = i + 1) mem[i] = 32'h0000_006f;
        for (i = 0; i < CORE_WORDS; i = i + 1) mem[i] = CORE_PROGRAM[i];

        // Reset is released on a falling edge, so no clocked block can sample a racing value.
        repeat (4) @(negedge clk);
        rst = 0;
        // Run until the pc leaves the program, exactly where the simulator stops: past the end,
        // the core would fetch zeros, take an illegal-instruction trap, and land in the handler
        // again. The budget is the guard against a core that never gets there.
        // Sampled on the falling edge so every value is settled: reading `pc` in the same time
        // step as the edge that changed it sees the old one, and one more fetch happens past
        // the end of the program before the loop notices.
        // The fetch runs ahead of retirement by the pipeline depth, so `pc` passing the end of
        // the program is not the program having finished — it is the last few instructions still
        // being in flight. Run on until the pipeline has had time to drain, and keep the guard
        // that a core which never gets there is a failure.
        cycles = 0;
        past = 0;
        begin : run
            forever begin
                @(negedge clk);
                cycles = cycles + 1;
                if (pc >= CORE_WORDS * 4) past = past + 1;
                if (past > 8 || cycles >= 4000) disable run;
            end
        end
        if (past == 0) $display("FAIL core never reached the end of its program");

        for (i = 0; i < 32; i = i + 1) begin
            dbg_sel = i;
            #1;
            if (trace_verbose)
                $display("  x%0d = %08x (want %08x)", i, out[CORE_DBG_MSB:CORE_DBG_LSB], CORE_WANT[i]);
            trace_case("reg", i, 0, out[CORE_DBG_MSB:CORE_DBG_LSB], CORE_WANT[i]);
        end

        for (i = 0; i < CORE_MEM_WORDS; i = i + 1) begin
            if (trace_verbose)
                $display("  mem[%08x] = %08x (want %08x)",
                         CORE_DATA + i * 4, mem[CORE_DATA[11:2] + i], CORE_MEM[i]);
            trace_case("mem", i, 0, mem[CORE_DATA[11:2] + i], CORE_MEM[i]);
        end

        trace_end("the core's memory and registers are the simulator's");
        $finish;
    end
endmodule
