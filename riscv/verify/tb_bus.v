`timescale 1ns/1ps
// The generated bus, driven the way the CPU will drive it.
//
// This is the test that matters for the table: every address below comes from
// riscv/machine/src/spec.rs, and the decode, the per-device offset and the mux are all
// generated. If a region changes in the table and the bus is not regenerated, this fails.
`include "../build/generated/bench/bus_io.vh"
`include "trace.vh"

module tb_bus;
    `include "../build/generated/bench/kernel_memory.vh"
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    reg         valid = 0, write = 0;
    reg  [31:0] addr = 0, wdata = 0;
    reg  [3:0]  strb = 0;
    wire [BUSOUT_BITS-1:0] out;
    wire        ready = out[BUSOUT_READY_MSB];
    wire [31:0] rdata = out[BUSOUT_RDATA_MSB:BUSOUT_RDATA_LSB];
    // The bus's `irq` is a mask, one bit per `mcause` code — the way `mip` is numbered. The timer
    // is code 7, so this is the bit the bench is about.
    wire [31:0] irq = out[BUSOUT_IRQ_MSB:BUSOUT_IRQ_LSB];
    wire        timer_irq = irq[7];
    wire        tx_valid = out[BUSOUT_TX_MSB];
    wire [7:0]  tx = out[BUSOUT_TX_LSB+7:BUSOUT_TX_LSB];
    wire        halt_valid = out[BUSOUT_HALT_MSB];
    wire [7:0]  halt_code = out[BUSOUT_HALT_LSB+7:BUSOUT_HALT_LSB];

    // The carrier's pad. Nobody is pressing anything in this bench, and an unconnected input is an
    // `x` that lands in the interrupt mask — which is how this was found.
    reg  [15:0] keys = 0;

    bus dut (
        .clk_i(clk), .rst_i(rst), .valid_i(valid), .write_i(write),
        .addr_i(addr), .wdata_i(wdata), .strb_i(strb), .pad_i(keys), .output__(out)
    );

    reg [7:0] printed [0:15];
    integer printed_n = 0;

    // halt is combinational on the write cycle, so it has to be caught as it happens
    reg       halted = 0;
    reg [7:0] halt_seen = 0;
    always @(posedge clk) if (valid && write && halt_valid) begin
        halted = 1;
        halt_seen = halt_code;
    end
    always @(posedge clk) if (valid && write && tx_valid && printed_n < 16) begin
        printed[printed_n] = tx;
        printed_n = printed_n + 1;
    end

    task automatic check(input [31:0] got, input [31:0] want, input [8*12-1:0] what);
        begin
            trace_case(what, 0, 0, got, want);
        end
    endtask

    // One bus transaction. Returns 0 if the bus never acked.
    task automatic xact(input w, input [31:0] a, input [31:0] d, input [3:0] s,
                        output [31:0] got, output acked);
        begin
            @(negedge clk);
            valid = 1; write = w; addr = a; wdata = d; strb = s;
            @(posedge clk); #1;
            acked = ready;
            got = rdata;
            if (trace_verbose) describe_bus_out(out, a);
            @(negedge clk);
            valid = 0; write = 0; strb = 0;
            @(negedge clk);
        end
    endtask

    // A transaction that should be refused: hold it for a few cycles, expect no ack.
    task automatic expect_no_ack(input [31:0] a);
        begin
            @(negedge clk);
            valid = 1; write = 0; addr = a; strb = 4'b1111;
            repeat (4) begin
                @(posedge clk); #1;
                trace_case("unmapped ack", a, 0, ready, 0);
            end
            @(negedge clk);
            valid = 0; strb = 0;
        end
    endtask

    reg [31:0] t0, t1, got;
    reg acked;

    initial begin
        trace_begin("bus");
        repeat (3) @(negedge clk);
        rst = 0;
        repeat (2) @(negedge clk);

        // console: a write at 0x8000_0000 leaves a byte on tx
        xact(1'b1, 32'h8000_0000, 32'h48, 4'b0001, got, acked);
        check({31'd0, acked}, 1, "console ack");
        xact(1'b1, 32'h8000_0000, 32'h69, 4'b0001, got, acked);
        repeat (2) @(negedge clk);
        check(printed_n, 2, "tx count");
        check(printed[0], 8'h48, "tx byte 0");
        check(printed[1], 8'h69, "tx byte 1");

        // bram: word round trip through the bus
        xact(1'b1, KERNEL_CODE_BASE + 16, 32'hCAFE_F00D, 4'b1111, got, acked);
        check({31'd0, acked}, 1, "bram ack");
        xact(1'b0, KERNEL_CODE_BASE + 16, 32'd0, 4'b1111, got, acked);
        check(got, 32'hCAFE_F00D, "bram word");

        // bram: a byte store leaves the neighbours alone
        xact(1'b1, KERNEL_CODE_BASE + 16, 32'h0000_0055, 4'b0001, got, acked);
        xact(1'b0, KERNEL_CODE_BASE + 16, 32'd0, 4'b1111, got, acked);
        check(got, 32'hCAFE_F055, "bram byte");

        // Distinct physical RAMs must not alias, even at the same local offset.
        xact(1'b1, KERNEL_DATA_BASE + 16, 32'h1234_5678, 4'b1111, got, acked);
        check({31'd0, acked}, 1, "data ack");
        xact(1'b0, KERNEL_DATA_BASE + 16, 32'd0, 4'b1111, got, acked);
        check(got, 32'h1234_5678, "data word");
        xact(1'b0, KERNEL_CODE_BASE + 16, 32'd0, 4'b1111, got, acked);
        check(got, 32'hCAFE_F055, "no alias");

        // timer: mtime advances, and its offset is region-local
        xact(1'b0, 32'h8004_0000, 32'd0, 4'b1111, t0, acked);
        repeat (20) @(negedge clk);
        xact(1'b0, 32'h8004_0000, 32'd0, 4'b1111, t1, acked);
        check(t1 > t0, 1, "mtime");

        // timer: arming the compare raises irq through the bus
        xact(1'b1, 32'h8004_000c, 32'h0, 4'b1111, got, acked);
        xact(1'b1, 32'h8004_0008, t1 + 32'd30, 4'b1111, got, acked);
        repeat (60) @(negedge clk);
        check({31'd0, timer_irq}, 1, "timer irq");
        xact(1'b0, 32'h0000_0010, 32'd0, 4'b1111, got, acked);
        check({31'd0, timer_irq}, 1, "irq off addr");
        xact(1'b1, 32'h8004_0008, 32'hFFFF_FF00, 4'b1111, got, acked);
        repeat (2) @(negedge clk);
        check({31'd0, timer_irq}, 0, "irq clears");
        // And the mask is the whole word: the timer's bit is bit 7 (`mcause` 7's bit), so a `mip`
        // readback of 0x80 is what a handler would see.
        check(irq, 32'd0, "the mask is empty when nothing is pending");

        // exit: a byte here halts the machine with it
        check({31'd0, halted}, 0, "halt initial");
        xact(1'b1, 32'h8000_1000, 32'h0000_002A, 4'b0001, got, acked);
        check({31'd0, halted}, 1, "halt asserted");
        check(halt_seen, 8'h2A, "exit code");

        // mailbox: sixteen words that stay put
        xact(1'b1, 32'h8008_0000, 32'h1111_1111, 4'b1111, got, acked);
        xact(1'b1, 32'h8008_0004, 32'hDEAD_BEEF, 4'b1111, got, acked);
        xact(1'b1, 32'h8008_0008, 32'h0000_0001, 4'b1111, got, acked);
        xact(1'b0, 32'h8008_0004, 32'd0, 4'b1111, got, acked);
        check(got, 32'hDEAD_BEEF, "mailbox word1");
        xact(1'b0, 32'h8008_0000, 32'd0, 4'b1111, got, acked);
        check(got, 32'h1111_1111, "mailbox word0");
        xact(1'b0, 32'h8008_0008, 32'd0, 4'b1111, got, acked);
        check(got, 32'h0000_0001, "mailbox word2");

        // declared but unanswered, and not declared at all
        expect_no_ack(32'h9000_0000); // sdram: in the table, no device yet
        expect_no_ack(32'h4000_0000); // unmapped

        trace_end("the generated bus decodes, dispatches and muxes");
        $finish;
    end
endmodule
