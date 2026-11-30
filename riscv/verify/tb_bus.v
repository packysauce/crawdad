`timescale 1ns/1ps
// The generated bus, driven the way the CPU will drive it.
//
// This is the test that matters for the table: every address below comes from
// riscv/machine/src/spec.rs, and the decode, the per-device offset and the mux are all
// generated. If a region changes in the table and the bus is not regenerated, this fails.
`include "../bench/device_io.vh"

module tb_bus;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    reg         valid = 0, write = 0;
    reg  [31:0] addr = 0, wdata = 0;
    reg  [3:0]  strb = 0;
    wire [DEVICE_BITS-1:0] out;
    wire        ready = out[DEVOUT_READY_MSB];
    wire [31:0] rdata = out[DEVOUT_RDATA_MSB:DEVOUT_RDATA_LSB];
    wire        irq = out[DEVOUT_IRQ_MSB];
    wire        tx_valid = out[DEVOUT_TX_MSB];
    wire [7:0]  tx = out[DEVOUT_TX_LSB+7:DEVOUT_TX_LSB];
    wire        halt_valid = out[DEVOUT_HALT_MSB];
    wire [7:0]  halt_code = out[DEVOUT_HALT_LSB+7:DEVOUT_HALT_LSB];

    bus dut (
        .clk_i(clk), .rst_i(rst), .valid_i(valid), .write_i(write),
        .addr_i(addr), .wdata_i(wdata), .strb_i(strb), .output__(out)
    );

    reg     verbose = 0; // +VERBOSE logs every transaction by name
    integer checks = 0;
    integer errors = 0;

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

    task automatic check(input [31:0] got, input [31:0] want, input [8*44-1:0] what);
        begin
            checks = checks + 1;
            if (got !== want) begin
                errors = errors + 1;
                $display("FAIL %0s: got %08x want %08x", what, got, want);
            end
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
            if (verbose) describe_out(out, a);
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
                if (ready) begin
                    errors = errors + 1;
                    $display("FAIL %08x was acked but has no device", a);
                end
            end
            @(negedge clk);
            valid = 0; strb = 0;
        end
    endtask

    reg [31:0] t0, t1, got;
    reg acked;

    initial begin
        if ($test$plusargs("VERBOSE")) verbose = 1;
        repeat (3) @(negedge clk);
        rst = 0;
        repeat (2) @(negedge clk);

        // console: a write at 0x8000_0000 leaves a byte on tx
        xact(1'b1, 32'h8000_0000, 32'h48, 4'b0001, got, acked);
        check({31'd0, acked}, 1, "console write acked");
        xact(1'b1, 32'h8000_0000, 32'h69, 4'b0001, got, acked);
        repeat (2) @(negedge clk);
        check(printed_n, 2, "two bytes reached tx");
        check(printed[0], 8'h48, "tx byte 0");
        check(printed[1], 8'h69, "tx byte 1");

        // bram: word round trip through the bus
        xact(1'b1, 32'h0000_0010, 32'hCAFE_F00D, 4'b1111, got, acked);
        check({31'd0, acked}, 1, "bram write acked");
        xact(1'b0, 32'h0000_0010, 32'd0, 4'b1111, got, acked);
        check(got, 32'hCAFE_F00D, "bram word through the bus");

        // bram: a byte store leaves the neighbours alone
        xact(1'b1, 32'h0000_0010, 32'h0000_0055, 4'b0001, got, acked);
        xact(1'b0, 32'h0000_0010, 32'd0, 4'b1111, got, acked);
        check(got, 32'hCAFE_F055, "bram byte through the bus");

        // timer: mtime advances, and its offset is region-local
        xact(1'b0, 32'h8004_0000, 32'd0, 4'b1111, t0, acked);
        repeat (20) @(negedge clk);
        xact(1'b0, 32'h8004_0000, 32'd0, 4'b1111, t1, acked);
        checks = checks + 1;
        if (t1 <= t0) begin
            errors = errors + 1;
            $display("FAIL mtime did not advance: %08x then %08x", t0, t1);
        end

        // timer: arming the compare raises irq through the bus
        xact(1'b1, 32'h8004_000c, 32'h0, 4'b1111, got, acked);
        xact(1'b1, 32'h8004_0008, t1 + 32'd30, 4'b1111, got, acked);
        repeat (60) @(negedge clk);
        check({31'd0, irq}, 1, "irq reached the bus");
        xact(1'b1, 32'h8004_0008, 32'hFFFF_FF00, 4'b1111, got, acked);
        repeat (2) @(negedge clk);
        check({31'd0, irq}, 0, "irq cleared through the bus");

        // exit: a byte here halts the machine with it
        check({31'd0, halted}, 0, "no halt before the write");
        xact(1'b1, 32'h8000_1000, 32'h0000_002A, 4'b0001, got, acked);
        check({31'd0, halted}, 1, "halt asserted");
        check(halt_seen, 8'h2A, "halt carries the exit code");

        // mailbox: sixteen words that stay put
        xact(1'b1, 32'h8008_0000, 32'h1111_1111, 4'b1111, got, acked);
        xact(1'b1, 32'h8008_0004, 32'hDEAD_BEEF, 4'b1111, got, acked);
        xact(1'b1, 32'h8008_0008, 32'h0000_0001, 4'b1111, got, acked);
        xact(1'b0, 32'h8008_0004, 32'd0, 4'b1111, got, acked);
        check(got, 32'hDEAD_BEEF, "mailbox word 1");
        xact(1'b0, 32'h8008_0000, 32'd0, 4'b1111, got, acked);
        check(got, 32'h1111_1111, "mailbox word 0");
        xact(1'b0, 32'h8008_0008, 32'd0, 4'b1111, got, acked);
        check(got, 32'h0000_0001, "mailbox word 2");

        // declared but unanswered, and not declared at all
        expect_no_ack(32'h9000_0000); // sdram: in the table, no device yet
        expect_no_ack(32'h4000_0000); // unmapped

        if (errors == 0) begin
            $display("--- %0d checks, 0 failures", checks);
            $display("RESULT: PASS - the generated bus decodes, dispatches and muxes");
        end else begin
            $display("RESULT: FAIL - %0d of %0d checks failed", errors, checks);
        end
        $finish;
    end
endmodule
