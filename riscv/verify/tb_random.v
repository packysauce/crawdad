`timescale 1ns/1ps
// One generated program, against the simulator.
//
// The program and the state it must end with are files (`soc random` wrote them, `riscv/isa` is
// the oracle), so this bench compiles once and runs for as many seeds as the script asks. What it
// compares is the whole architectural state: thirty-two registers and sixteen words of memory.
//
// +PROGRAM=<hex> +WANT=<hex> +WORDS=<n> are required; the script passes all three.
`include "../build/generated/bench/core_io.vh"
`include "trace.vh"

module tb_random;
    // The generator's `random::DATA`. If the two ever disagree the comparison reads the wrong
    // words and fails, which is the failure mode we want — not a silent pass.
    localparam DATA = 32'h0000_0400;
    localparam MEM_WORDS = 16;

    reg clk = 0;
    always #1 clk = ~clk;

    reg         rst = 1;
    reg         ready = 0;
    reg  [31:0] rdata = 0;
    reg  [31:0] irq = 32'd0;   // random programs take no trap, so the timer stays quiet
    reg  [4:0]  dbg_sel = 0;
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

    reg [31:0] mem  [0:1023];
    reg [31:0] want [0:48];   // 32 registers, the memory window, then the retire count
    integer i, b, words, cycles;
    integer cpi100;
    integer retirements;
    reg [8*256-1:0] program_path, want_path;

    // The same file `soc spans` reads, written by the hardware: one complete event per
    // retirement, stamped with the cycle it landed on. The Rust side writes the spans inside an
    // instruction; this writes the instruction itself, so one renderer can draw both.
    integer rvfi_trace;
    reg [8*256-1:0] rvfi_trace_path;
    integer last_retire;
    reg rvfi_first;

    task rvfi_open;
        begin
            rvfi_trace = 0;
            last_retire = 0;
            rvfi_first = 1;
            if ($value$plusargs("RVFI_TRACE=%s", rvfi_trace_path)) begin
                rvfi_trace = $fopen(rvfi_trace_path, "w");
                if (rvfi_trace) begin
                    $fdisplay(rvfi_trace, "[");
                    $fdisplay(rvfi_trace, "{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":0,\"args\":{\"name\":\"core\"}}");
                    // Chrome's format has no unit, so say it in a metadata event `soc spans` reads.
                    $fdisplay(rvfi_trace, ",{\"name\":\"clock\",\"ph\":\"M\",\"pid\":1,\"tid\":0,\"args\":{\"unit\":\"cycles\"}}");
                    rvfi_first = 0;
                end
            end
        end
    endtask

    task rvfi_event(input [31:0] at, input [31:0] insn, input [31:0] rd);
        begin
            if (rvfi_trace) begin
                if (!rvfi_first) $fdisplay(rvfi_trace, ",");
                rvfi_first = 0;
                $fdisplay(rvfi_trace,
                    "{\"name\":\"retire\",\"ph\":\"X\",\"ts\":%0d,\"dur\":%0d,\"pid\":1,\"tid\":0,\"args\":{\"detail\":\"%08x %08x rd=%0d\"}}",
                    last_retire, cycles - last_retire, at, insn, rd);
            end
            last_retire = cycles;
        end
    endtask

    // Every reported instruction is one retirement, and the count is what the simulator promises.
    // Count only what is inside the program: the bench may clock a little past the end, where
    // the filler `jal x0, 0` retires harmlessly, and the simulator stops before it.
    always @(posedge clk)
        if (out[CORE_RVFI_VALID_MSB] && !rst &&
            (out[CORE_RVFI_PC_RDATA_MSB:CORE_RVFI_PC_RDATA_LSB] < words * 4)) begin
            // The reported instruction must be the word at the reported address: one invariant
            // that catches a pc/insn pair drifting apart, without needing an oracle.
            trace_case("insn@pc", retirements, 0,
                       out[CORE_RVFI_INSN_MSB:CORE_RVFI_INSN_LSB],
                       mem[out[CORE_RVFI_PC_RDATA_MSB:CORE_RVFI_PC_RDATA_LSB] >> 2]);
            retirements <= retirements + 1;
            rvfi_event(out[CORE_RVFI_PC_RDATA_MSB:CORE_RVFI_PC_RDATA_LSB],
                       out[CORE_RVFI_INSN_MSB:CORE_RVFI_INSN_LSB],
                       out[CORE_RVFI_RD_ADDR_MSB:CORE_RVFI_RD_ADDR_LSB]);
            if ($test$plusargs("RVFI_LIST"))
                $display("  rvfi %08x %08x rd=%0d=%08x",
                         out[CORE_RVFI_PC_RDATA_MSB:CORE_RVFI_PC_RDATA_LSB],
                         out[CORE_RVFI_INSN_MSB:CORE_RVFI_INSN_LSB],
                         out[CORE_RVFI_RD_ADDR_MSB:CORE_RVFI_RD_ADDR_LSB],
                         out[CORE_RVFI_RD_WDATA_MSB:CORE_RVFI_RD_WDATA_LSB]);
        end

    always @(posedge clk) begin
        ready <= req_valid && !rst;
        if (req_valid && !rst) begin
            rdata <= mem[req_addr[11:2]];
            if (req_write)
                for (b = 0; b < 4; b = b + 1)
                    if (req_strb[b]) mem[req_addr[11:2]][b*8 +: 8] <= req_wdata[b*8 +: 8];
        end
    end

    initial begin
        trace_begin("random");
        rvfi_open;
        if (!$value$plusargs("PROGRAM=%s", program_path)) begin
            $display("FAIL: +PROGRAM=<file> is required");
            $fatal(1);
        end
        if (!$value$plusargs("WANT=%s", want_path)) begin
            $display("FAIL: +WANT=<file> is required");
            $fatal(1);
        end
        if (!$value$plusargs("WORDS=%d", words)) begin
            $display("FAIL: +WORDS=<n> is required");
            $fatal(1);
        end

        for (i = 0; i < 1024; i = i + 1) mem[i] = 32'h0;
        $readmemh(program_path, mem);
        // Past the program, `jal x0, 0`: an extra fetch spins instead of trapping in the handler.
        for (i = words; i < DATA[11:2]; i = i + 1) mem[i] = 32'h0000_006f;
        $readmemh(want_path, want);

        retirements = 0;
        repeat (4) @(negedge clk);
        rst = 0;

        cycles = 0;
        while ((pc < words * 4) && (cycles < 20000)) begin
            @(negedge clk);
            cycles = cycles + 1;
        end
        if (cycles >= 20000) begin
            $display("FAIL: the pc never left the program");
            $fatal(1);
        end

        for (i = 0; i < 32; i = i + 1) begin
            dbg_sel = i;
            #1;
            trace_case("reg", i, 0, out[CORE_DBG_MSB:CORE_DBG_LSB], want[i]);
        end
        for (i = 0; i < MEM_WORDS; i = i + 1)
            trace_case("mem", i, 0, mem[DATA[11:2] + i], want[32 + i]);

        // RVFI: as many retirements as the simulator, and every one names the word it fetched.
        // This is what makes the port a claim rather than a decoration.
        trace_case("retired", 0, 0, retirements, want[48]);
        // Cycles per retired instruction, in hundredths. Nothing was reporting this, so every
        // judgement about what a pipeline stage costs was being made from memory. The bound is
        // deliberately loose — it is a tripwire for a structural regression, not a target. The
        // exact figure prints under `+VERBOSE` and lands in the trace file.
        cpi100 = (retirements == 0) ? 0 : (cycles * 100) / retirements;
        trace_case("cpi x100 under 800", cpi100, retirements, (cpi100 < 800) ? 1 : 0, 1);
        // Also on stdout, so the harness's own logs carry it and `soc measure` can read a number
        // instead of re-running a simulation to ask for one.
        $display("cpi %0d.%02d cycles=%0d retired=%0d", cpi100 / 100, cpi100 % 100, cycles, retirements);

        trace_end("a random program ends where the simulator says");
        if (rvfi_trace) begin
            $fdisplay(rvfi_trace, "]");
            $fclose(rvfi_trace);
        end
        $finish;
    end
endmodule
