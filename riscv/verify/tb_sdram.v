`timescale 1ns/1ps
// SDRAM controller testbench: init, row hits, row misses, bank switches, byte-masked
// writes, a refresh gap and random traffic. Passes only if the model saw zero timing
// violations and every read returned what was written.
module tb_sdram;
    reg clk = 0;
    reg rst = 1;

    wire [56:0] dut_out;
    wire [12:0] addr;
    wire [1:0]  ba;
    wire [15:0] ctrl_dq_out;
    wire        ctrl_dq_oe;
    wire [1:0]  dqm;
    wire        ras_n, cas_n, we_n, cs_n, cke;
    wire        ack, rvalid;
    wire [15:0] rdata;

    assign {addr, ba, ctrl_dq_out, ctrl_dq_oe, dqm, ras_n, cas_n, we_n, cs_n, cke, ack, rdata, rvalid} = dut_out;

    reg         req_valid = 0;
    reg         req_write = 0;
    reg  [25:0] req_addr = 0;
    reg  [15:0] req_wdata = 0;
    reg  [1:0]  req_be = 2'b11;

    // shared data bus: the memory drives during reads, the controller during writes
    wire [15:0] mem_dq_out;
    wire        mem_dq_oe;
    wire [15:0] dq_bus = mem_dq_oe ? mem_dq_out : (ctrl_dq_oe ? ctrl_dq_out : 16'hzzzz);

    sdram dut (
        .clk_i       (clk),
        .rst_i       (rst),
        .req_valid_i (req_valid),
        .req_write_i (req_write),
        .req_addr_i  (req_addr),
        .req_wdata_i (req_wdata),
        .req_be_i    (req_be),
        .dq_in_i     (dq_bus),
        .output__    (dut_out)
    );

    sdram_model model (
        .clk(clk), .cke(cke), .cs_n(cs_n), .ras_n(ras_n), .cas_n(cas_n), .we_n(we_n),
        .addr(addr), .ba(ba), .dqm(dqm), .dq_in(dq_bus),
        .dq_out(mem_dq_out), .dq_oe(mem_dq_oe)
    );

    always #5 clk = ~clk;   // 100 MHz

    integer checks = 0;
    integer data_errors = 0;

    task do_write;
        input [25:0] a;
        input [15:0] d;
        input [1:0]  be;
        begin
            @(negedge clk);
            req_addr = a; req_wdata = d; req_be = be; req_write = 1; req_valid = 1;
            while (!ack) @(negedge clk);
            req_valid = 0; req_write = 0;
        end
    endtask

    task do_read;
        input [25:0] a;
        input [15:0] want;
        begin
            @(negedge clk);
            req_addr = a; req_write = 0; req_be = 2'b11; req_valid = 1;
            while (!ack) @(negedge clk);
            req_valid = 0;
            while (!rvalid) @(negedge clk);
            checks = checks + 1;
            if (rdata !== want) begin
                data_errors = data_errors + 1;
                if (data_errors <= 10)
                    $display("DATA ERROR addr=%07h got %04h wanted %04h", a, rdata, want);
            end
        end
    endtask

    function [25:0] waddr;
        input integer bank;
        input integer row;
        input integer col;
        begin
            waddr = {bank[1:0], row[12:0], col[9:0]} << 1;
        end
    endfunction

    integer i, bank, row, col;
    reg [15:0] pattern;

    initial begin
        rst = 1;
        repeat (5) @(negedge clk);
        rst = 0;

        $display("waiting for controller init...");
        repeat (15400) @(negedge clk);

        $display("phase 1: row hits");
        for (i = 0; i < 64; i = i + 1) do_write(waddr(0, 0, i), 16'h5A5A ^ i, 2'b11);
        for (i = 0; i < 64; i = i + 1) do_read (waddr(0, 0, i), 16'h5A5A ^ i);

        $display("phase 2: row misses");
        do_write(waddr(0, 1, 3), 16'h1111, 2'b11);
        do_read (waddr(0, 0, 3), 16'h5A59);
        do_read (waddr(0, 1, 3), 16'h1111);
        do_write(waddr(0, 2, 3), 16'h2222, 2'b11);
        do_read (waddr(0, 2, 3), 16'h2222);
        do_read (waddr(0, 1, 3), 16'h1111);

        $display("phase 3: banks");
        for (bank = 0; bank < 4; bank = bank + 1) do_write(waddr(bank, 5, bank), 16'hA000 + bank, 2'b11);
        for (bank = 0; bank < 4; bank = bank + 1) do_read (waddr(bank, 5, bank), 16'hA000 + bank);

        $display("phase 4: DQM byte masking");
        do_write(waddr(1, 7, 7), 16'hFFFF, 2'b11);
        do_write(waddr(1, 7, 7), 16'h00AA, 2'b01);   // be[0] = lower byte -> AA lands low
        do_read (waddr(1, 7, 7), 16'hFFAA);
        do_write(waddr(1, 7, 7), 16'hBB00, 2'b10);   // be[1] = upper byte -> BB lands high
        do_read (waddr(1, 7, 7), 16'hBBAA);

        $display("phase 5: refresh");
        repeat (2000) @(negedge clk);
        do_read (waddr(0, 0, 0), 16'h5A5A);
        do_read (waddr(1, 7, 7), 16'hBBAA);

        $display("phase 6: the top of the chip");
        // 64 MiB needs 26 address bits. A 25-bit port lost the top bit, so anything past
        // 32 MiB aliased onto the bottom half and this phase is what catches it.
        do_write(26'h01FF_FFFE, 16'h0F0F, 2'b11); // the aliasing target, if the bit is lost
        do_write(26'h03FF_FFFE, 16'hA5A5, 2'b11);
        do_write(26'h0200_0000, 16'hBEEF, 2'b11);
        do_read (26'h01FF_FFFE, 16'h0F0F); // untouched => no aliasing
        do_read (26'h03FF_FFFE, 16'hA5A5);
        do_read (26'h0200_0000, 16'hBEEF);

        $display("phase 7: random traffic");
        for (i = 0; i < 200; i = i + 1) begin
            bank = $urandom % 4;
            row  = $urandom % 8;
            col  = $urandom % 64;
            pattern = $urandom;
            do_write(waddr(bank, row, col), pattern, 2'b11);
            do_read (waddr(bank, row, col), pattern);
        end

        repeat (50) @(negedge clk);
        $display("--- %0d reads checked, %0d data errors", checks, data_errors);
        model.report;
        if (data_errors == 0 && model.violations == 0)
            $display("RESULT: PASS - %0d accesses, 0 data errors, 0 timing violations", checks);
        else
            $display("RESULT: FAIL - %0d data errors, %0d timing violations", data_errors, model.violations);
        $finish;
    end
endmodule
