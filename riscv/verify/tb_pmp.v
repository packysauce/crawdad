`timescale 1ns/1ps
`include "../build/generated/bench/core_io.vh"

module tb_pmp;
    `include "trace.vh"

    reg clk = 0;
    always #1 clk = ~clk;
    reg rst = 1;
    reg ready = 0;
    reg [31:0] rdata = 0;
    wire [CORE_BITS-1:0] out;
    core dut (.clk_i(clk), .rst_i(rst), .ready_i(ready), .rdata_i(rdata),
              .irq_i(32'd0), .dbg_sel_i(5'b0), .output__(out));

    wire valid = out[CORE_VALID_MSB:CORE_VALID_LSB];
    wire write = out[CORE_WRITE_MSB:CORE_WRITE_LSB];
    wire [31:0] addr = out[CORE_ADDR_MSB:CORE_ADDR_LSB];
    wire [31:0] wdata = out[CORE_WDATA_MSB:CORE_WDATA_LSB];
    wire [3:0] strb = out[CORE_STRB_MSB:CORE_STRB_LSB];
    wire [31:0] pc = out[CORE_PC_MSB:CORE_PC_LSB];
    reg [31:0] mem [0:1023];
    reg [31:0] want [0:127];
    integer n = 0;
    integer checks = 0;
    integer i, b, run, cycles;
    reg [31:0] bad_insn;

    always @(posedge clk) begin
        ready <= valid && !rst;
        if (valid && !rst) begin
            rdata <= mem[addr[11:2]];
            if (write)
                for (b = 0; b < 4; b = b + 1)
                    if (strb[b]) mem[addr[11:2]][b*8 +: 8] <= wdata[b*8 +: 8];
        end
    end

    task emit(input [31:0] insn);
        begin mem[n] = insn; n = n + 1; end
    endtask

    task load2(input [31:0] value);
        reg [31:0] upper;
        begin
            upper = (value + 32'h800) & 32'hfffff000;
            emit(upper | (2 << 7) | 32'h37);
            emit(((value & 32'hfff) << 20) | (2 << 15) | (2 << 7) | 32'h13);
        end
    endtask

    task csr_write(input [11:0] csr);
        begin emit((csr << 20) | (2 << 15) | (1 << 12) | 32'h73); end
    endtask

    task record_result(input [31:0] expected);
        reg [31:0] offset;
        begin
            offset = checks * 4;
            emit(((offset >> 5) << 25) | (3 << 20) | (1 << 15)
                 | (2 << 12) | ((offset & 31) << 7) | 32'h23);
            want[checks] = expected;
            checks = checks + 1;
        end
    endtask

    task csr_check(input [11:0] csr, input [31:0] expected);
        begin
            emit((csr << 20) | (2 << 12) | (3 << 7) | 32'h73);
            record_result(expected);
        end
    endtask

    task csr_op_check(input [11:0] csr, input [2:0] op, input [31:0] expected);
        begin
            emit((csr << 20) | (2 << 15) | (op << 12) | (3 << 7) | 32'h73);
            record_result(expected);
        end
    endtask

    initial begin
        trace_begin("pmp");
        for (i = 0; i < 1024; i = i + 1) mem[i] = 0;
        emit(32'h40000093); // addi x1, x0, 0x400
        for (i = 0; i < 4; i = i + 1) csr_check(12'h3a0 + i, 0);
        for (i = 0; i < 16; i = i + 1) csr_check(12'h3b0 + i, 0);
        load2(32'hffffffff);
        for (i = 0; i < 16; i = i + 1) begin
            csr_write(12'h3b0 + i);
            csr_check(12'h3b0 + i, 32'h3fffffff);
        end
        load2(32'h7f1e1009);
        csr_write(12'h3a0);
        csr_check(12'h3a0, 32'h1f1c1009);
        load2(2);
        csr_op_check(12'h3a0, 3'b010, 32'h1f1c1009);
        csr_check(12'h3a0, 32'h1f1c100b);
        csr_op_check(12'h3a0, 3'b011, 32'h1f1c100b);
        csr_check(12'h3a0, 32'h1f1c1009);
        load2(0);
        csr_write(12'h3b1);
        csr_check(12'h3b1, 0);
        load2(32'h7f1e1809);
        csr_write(12'h3a0);
        csr_check(12'h3b1, 0);
        load2(32'h7f1e1009);
        csr_write(12'h3a0);
        load2(32'h00000089);
        csr_write(12'h3a1);
        load2(0);
        csr_write(12'h3b3);
        csr_write(12'h3b4);
        csr_write(12'h3a1);
        csr_check(12'h3b3, 32'h3fffffff);
        csr_check(12'h3b4, 32'h3fffffff);
        csr_check(12'h3a1, 32'h00000089);
        csr_write(12'h3a0);
        csr_check(12'h3a0, 0);
        load2(32'h80000080);
        csr_write(12'h3a2);
        load2(32'hffffffff);
        csr_write(12'h3a2);
        csr_check(12'h3a2, 32'h809f9f80);
        load2(32'h80000000);
        csr_write(12'h3a3);
        load2(0);
        csr_write(12'h3be);
        csr_write(12'h3bf);
        csr_check(12'h3be, 0);
        csr_check(12'h3bf, 32'h3fffffff);
        csr_check(12'h3a3, 32'h80000000);
        emit(32'h00000013);

        for (run = 0; run < 2; run = run + 1) begin
            rst = 1;
            repeat (4) @(negedge clk);
            rst = 0;
            cycles = 0;
            while (pc < n * 4 && cycles < 4000) begin
                @(negedge clk);
                cycles = cycles + 1;
            end
            trace_case("timeout", run, 0, cycles < 4000, 1);
            for (i = 0; i < checks; i = i + 1)
                trace_case("csr", run, i, mem[256+i], want[i]);
        end

        for (run = 0; run < 2; run = run + 1) begin
            for (i = 0; i < 256; i = i + 1) mem[i] = 0;
            n = 0;
            emit(32'h40000093);
            load2(32'h100);
            csr_write(12'h305);
            bad_insn = (((run == 0) ? 32'h3a4 : 32'h3c0) << 20)
                       | (2 << 12) | (3 << 7) | 32'h73;
            emit(bad_insn);
            n = 64;
            checks = 0;
            csr_check(12'h342, 2);
            csr_check(12'h343, bad_insn);
            emit(32'h00000013);
            rst = 1;
            repeat (4) @(negedge clk);
            rst = 0;
            cycles = 0;
            while (pc < n * 4 && cycles < 4000) begin
                @(negedge clk);
                cycles = cycles + 1;
            end
            trace_case("timeout", run, 1, cycles < 4000, 1);
            for (i = 0; i < checks; i = i + 1)
                trace_case("illegal", run, i, mem[256+i], want[i]);
        end
        trace_end("PMP CSRs reset, coerce and lock through the core");
        $finish;
    end
endmodule
