`timescale 1ns/1ps
// The devices, driven through the interface the bus will use.
//
// Nothing above them exists yet, so this is the bottom layer's harness: console bytes out, time in,
// memory that remembers, and the pad — the one device whose input is not the bus. If a port or a
// field position changes, this fails.
`include "../build/generated/bench/device_io.vh"

module tb_devices;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    integer errors = 0;
    integer checks = 0;

    // ---------------------------------------------------------------- console
    reg         c_valid = 0, c_write = 0;
    reg  [31:0] c_addr = 0, c_wdata = 0;
    reg  [3:0]  c_strb = 0;
    wire [DEVICE_BITS-1:0] c_out;
    wire [7:0]  c_tx = c_out[DEVOUT_TX_LSB+7:DEVOUT_TX_LSB];
    wire        c_tx_valid = c_out[DEVOUT_TX_MSB];

    console con (
        .clk_i(clk), .rst_i(rst), .valid_i(c_valid), .write_i(c_write),
        .addr_i(c_addr), .wdata_i(c_wdata), .strb_i(c_strb), .output__(c_out)
    );

    reg [7:0] sent [0:15];
    integer sent_n = 0;
    reg [7:0] printed [0:15];
    integer printed_n = 0;

    always @(posedge clk) if (c_valid && c_tx_valid && printed_n < 16) begin
        printed[printed_n] = c_tx;
        printed_n = printed_n + 1;
    end

    // ------------------------------------------------------------------ timer
    reg         t_valid = 0, t_write = 0;
    reg  [31:0] t_addr = 0, t_wdata = 0;
    reg  [3:0]  t_strb = 0;
    wire [DEVICE_BITS-1:0] t_out;
    wire [31:0] t_rdata = t_out[DEVOUT_RDATA_MSB:DEVOUT_RDATA_LSB];
    wire        t_irq = t_out[DEVOUT_IRQ_MSB];

    timer tim (
        .clk_i(clk), .rst_i(rst), .valid_i(t_valid), .write_i(t_write),
        .addr_i(t_addr), .wdata_i(t_wdata), .strb_i(t_strb), .output__(t_out)
    );

    // ------------------------------------------------------------------- bram
    reg         b_valid = 0, b_write = 0;
    reg  [31:0] b_addr = 0, b_wdata = 0;
    reg  [3:0]  b_strb = 0;
    wire [DEVICE_BITS-1:0] b_out;
    wire [31:0] b_rdata = b_out[DEVOUT_RDATA_MSB:DEVOUT_RDATA_LSB];
    wire        b_ready = b_out[DEVOUT_READY_MSB];

    bram mem (
        .clk_i(clk), .rst_i(rst), .valid_i(b_valid), .write_i(b_write),
        .addr_i(b_addr), .wdata_i(b_wdata), .strb_i(b_strb), .output__(b_out)
    );

    // ------------------------------------------------------------------- pad
    //
    // The only device with a port the bus does not provide: `keys`, sixteen buttons from the
    // carrier. There is no way to press one from the bus, which is the point — a write here does
    // nothing, and the register is the *rises*.
    reg         p_valid = 0, p_write = 0;
    reg  [31:0] p_addr = 0, p_wdata = 0;
    reg  [3:0]  p_strb = 0;
    reg  [15:0] p_keys = 0;
    wire [DEVICE_BITS-1:0] p_out;
    wire [31:0] p_rdata = p_out[DEVOUT_RDATA_MSB:DEVOUT_RDATA_LSB];
    wire        p_irq = p_out[DEVOUT_IRQ_MSB];

    buttons pad (
        .clk_i(clk), .rst_i(rst), .valid_i(p_valid), .write_i(p_write),
        .addr_i(p_addr), .wdata_i(p_wdata), .strb_i(p_strb), .keys_i(p_keys),
        .output__(p_out)
    );

    task automatic pad_read(output [31:0] d);
        begin
            @(negedge clk);
            p_valid = 1; p_write = 0;
            @(posedge clk); #1;
            d = p_rdata;
            @(negedge clk);
            p_valid = 0;
            // `answered` is a register, so the word is on the wire the cycle after the request; one
            // more edge lets the clear land before the next read.
            @(negedge clk);
        end
    endtask

    // ---------------------------------------------------------------- helpers
    task automatic check(input [31:0] got, input [31:0] want, input [8*40-1:0] what);
        begin
            checks = checks + 1;
            if (got !== want) begin
                errors = errors + 1;
                $display("FAIL %0s: got %08x want %08x", what, got, want);
            end
        end
    endtask

    task automatic console_write(input [7:0] b);
        begin
            @(negedge clk);
            c_valid = 1; c_write = 1; c_wdata = {24'd0, b}; c_strb = 4'b0001; c_addr = 0;
            sent[sent_n] = b;
            sent_n = sent_n + 1;
            @(negedge clk);
            c_valid = 0; c_write = 0; c_strb = 0;
        end
    endtask

    task automatic timer_write(input [31:0] a, input [31:0] d);
        begin
            @(negedge clk);
            t_valid = 1; t_write = 1; t_addr = a; t_wdata = d; t_strb = 4'b1111;
            @(negedge clk);
            t_valid = 0; t_write = 0; t_strb = 0;
        end
    endtask

    task automatic timer_read(input [31:0] a, output [31:0] d);
        begin
            @(negedge clk);
            t_valid = 1; t_write = 0; t_addr = a;
            @(posedge clk); #1;
            d = t_rdata;
            @(negedge clk);
            t_valid = 0;
        end
    endtask

    task automatic bram_write(input [31:0] a, input [31:0] d, input [3:0] s);
        begin
            @(negedge clk);
            b_valid = 1; b_write = 1; b_addr = a; b_wdata = d; b_strb = s;
            @(negedge clk);
            b_valid = 0; b_write = 0; b_strb = 0;
            @(negedge clk);
        end
    endtask

    task automatic bram_read(input [31:0] a, output [31:0] d);
        begin
            @(negedge clk);
            b_valid = 1; b_write = 0; b_addr = a;
            @(posedge clk); #1;
            checks = checks + 1;
            if (!b_ready) begin
                errors = errors + 1;
                $display("FAIL bram read at %08x: not ready one cycle later", a);
            end
            d = b_rdata;
            @(negedge clk);
            b_valid = 0;
        end
    endtask

    // ------------------------------------------------------------------- test
    reg [31:0] t0, t1, readback;

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        repeat (2) @(negedge clk);

        // console echoes what it is given
        console_write(8'h48); // H
        console_write(8'h69); // i
        repeat (2) @(negedge clk);
        check(printed_n, 2, "console printed two bytes");
        check(printed[0], 8'h48, "console byte 0");
        check(printed[1], 8'h69, "console byte 1");

        // time moves
        timer_read(32'h0, t0);
        repeat (20) @(negedge clk);
        timer_read(32'h0, t1);
        checks = checks + 1;
        if (t1 <= t0) begin
            errors = errors + 1;
            $display("FAIL timer did not advance: %08x then %08x", t0, t1);
        end

        // arming the compare raises the interrupt
        timer_write(32'hc, 32'h0);              // mtimecmp high word = 0
        timer_write(32'h8, t1 + 32'd30);        // low word = soon
        repeat (60) @(negedge clk);
        check({31'd0, t_irq}, 1, "timer irq after mtime passes mtimecmp");
        timer_write(32'h8, 32'hFFFF_FF00);      // push the compare far away
        repeat (2) @(negedge clk);
        check({31'd0, t_irq}, 0, "timer irq clears when mtimecmp moves");

        // memory remembers, words and bytes
        bram_write(32'h0000_0010, 32'hDEAD_BEEF, 4'b1111);
        bram_read(32'h0000_0010, readback);
        check(readback, 32'hDEAD_BEEF, "bram word round trip");

        bram_write(32'h0000_0010, 32'h0000_00AA, 4'b0001);
        bram_read(32'h0000_0010, readback);
        check(readback, 32'hDEAD_BEAA, "bram byte store touches only its lane");

        bram_write(32'h0000_3FFC, 32'h1234_5678, 4'b1111);
        bram_read(32'h0000_3FFC, readback);
        check(readback, 32'h1234_5678, "bram last word");

        // the pad: a press is a rise, the word is cleared by the read, and holding is not pressing
        check({31'd0, p_irq}, 0, "no press, no interrupt");
        pad_read(readback);
        check(readback, 32'd0, "nothing pressed");

        @(negedge clk); p_keys = 16'h0010;   // button 4
        @(negedge clk);
        check({31'd0, p_irq}, 1, "a press raises the pad's interrupt");
        pad_read(readback);
        check(readback, 32'h0000_0010, "the word says which button");
        repeat (2) @(negedge clk);
        check({31'd0, p_irq}, 0, "and the read took the news with it");

        // Still held: no new rise, so no second interrupt. This is the difference between a pad and
        // a level — a kernel that polled the keys word would see the button for ever.
        repeat (4) @(negedge clk);
        check({31'd0, p_irq}, 0, "holding a button is not pressing it again");

        @(negedge clk); p_keys = 0;
        @(negedge clk); p_keys = 16'h0400;   // button 10, released and pressed again
        @(negedge clk);
        check({31'd0, p_irq}, 1, "a second press interrupts again");
        pad_read(readback);
        check(readback, 32'h0000_0400, "and names the second button");

        if (errors == 0) begin
            $display("--- %0d checks, 0 failures", checks);
            $display("RESULT: PASS - console, timer, bram and the pad behave");
        end else begin
            $display("RESULT: FAIL - %0d of %0d checks failed", errors, checks);
        end
        $finish;
    end
endmodule
