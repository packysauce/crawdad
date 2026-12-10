`timescale 1ns/1ps
// The core against its own architectural properties, on a random program.
//
// The differential benches compare the RTL to the simulator, which catches a core that disagrees
// with its model. This bench catches the other case: a mistake the model shares, because both
// were written from the same table. The properties live in `riscv/soc/src/views/arch.rs` and
// arrive here as `arch_props.vh`, checked on every cycle of whatever program it is given.
//
// The program is written by `soc random` — the same generator the differential bench uses — so a
// property failure can be replayed against the simulator with the same seed.
//
// +PROGRAM=<path>  the program, one hex word per line (required)
// +CYCLES=<n>      how long to run (default 40000)
// +VERBOSE         print every failure as it happens
// +TRACEFILE=<p>   record the cases for `soc trace`
`include "../build/generated/bench/core_io.vh"
`include "trace.vh"

module tb_arch;
    reg clk = 0;
    always #1 clk = ~clk;

    reg         rst = 1;
    reg         ready = 0;
    reg  [31:0] rdata = 0;
    reg  [4:0]  dbg_sel = 0;
    reg  [31:0] irq = 32'd0;
    wire [CORE_BITS-1:0] out;

    // The properties read `out`, so they are included where `out` exists. The header declares its
    // own signal wires from the packed output and holds `past_valid`/`past_order`, which is why it
    // cannot sit at the top of the file with the offset table.
`include "../build/generated/bench/arch_props.vh"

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
    wire        halted    = out[CORE_HALTED_MSB:CORE_HALTED_LSB];

    // Sixteen kilobytes, answering the cycle after it is asked, like the real RAM.
    reg [31:0] mem [0:1023];
    integer i;
    integer b;
    integer cycles = 0;
    integer retired = 0;
    integer stores = 0;
    integer budget = 40000;
    reg [1023:0] program_path;

    always @(posedge clk) begin
        ready <= req_valid && !rst;
        if (req_valid && !rst) begin
            rdata <= mem[req_addr[11:2]];
            if (req_write) begin
                for (b = 0; b < 4; b = b + 1)
                    if (req_strb[b]) mem[req_addr[11:2]][b*8 +: 8] <= req_wdata[b*8 +: 8];
            end
        end
    end

    // Checked on the falling edge, when every value the edge produced has settled: sampling in
    // the same time step as the clock edge reads whichever of the two the simulator settles on,
    // and a one-cycle `rvfi_valid` pulse is exactly the thing that would be missed.
    always @(negedge clk) if (!rst) begin
        arch_check;
        // A property run that never retired an instruction checked nothing, and a run with no
        // store in it never exercised the strobe invariant. Both are silent passes, so they are
        // counted and reported rather than assumed.
        if (rvfi_valid) retired = retired + 1;
        if (req_valid && req_write) stores = stores + 1;
    end

    initial begin
        if (!$value$plusargs("PROGRAM=%s", program_path)) begin
            $display("FAIL tb_arch needs +PROGRAM=<hex file>");
            $finish;
        end
        if ($value$plusargs("CYCLES=%d", budget)) ;

        // Past the program, `jal x0, 0`: an instruction that does nothing and goes nowhere. A
        // core that fetches on past the end then spins instead of taking an illegal-instruction
        // trap, so the run keeps retiring and the checks keep accumulating.
        for (i = 0; i < 1024; i = i + 1) mem[i] = 32'h0000_006f;
        $readmemh(program_path, mem);

        trace_begin("arch");
        repeat (4) @(negedge clk);
        rst = 0;
        begin : run
            forever begin
                @(negedge clk);
                cycles = cycles + 1;
                // A halted core retires nothing, so there is nothing left to check.
                if (halted || cycles >= budget) disable run;
            end
        end

        arch_report;
        // The properties are not per-case comparisons, so they reach the harness as one case: the
        // count of violations against zero. That gives the standard RESULT line and exit code.
        trace_case("violations", cycles, 0, arch_failures, 0);
        trace_case("retirements", retired, 0, retired > 0 ? 1 : 0, 1);
        trace_case("stores", stores, 0, stores > 0 ? 1 : 0, 1);
        trace_end("every architectural property held on every cycle");
        $finish;
    end
endmodule
