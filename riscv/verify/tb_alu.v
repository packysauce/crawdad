`timescale 1ns/1ps
// The generated ALU against the arithmetic the simulator executes.
//
// The vectors are generated (riscv/bench/alu_vectors.vh) from `isa::alu`, which is the function
// `Cpu::step` calls — so this is a differential test and not a second opinion. Every operator is
// tried against every operand pair, and the pairs are corners: a shift past thirty-one, an
// overflow into the sign bit, an operand that is nothing but the sign bit.
//
// +VERBOSE shows every case and +TRACEFILE=<path> records all of them; see trace.vh.
`include "../build/generated/bench/alu_vectors.vh"
`include "trace.vh"

module tb_alu;
    reg  [3:0]  op = 0;
    reg  [31:0] a = 0;
    reg  [31:0] b = 0;
    wire [31:0] y;

    alu dut (.op_i(op), .a_i(a), .b_i(b), .output__(y));

    integer i;

    initial begin
        trace_begin("alu");
        for (i = 0; i < ALU_CASES; i = i + 1) begin
            op = ALU_OP[i];
            a  = ALU_A[i];
            b  = ALU_B[i];
            #1;
            trace_case(alu_name(ALU_OP[i]), a, b, y, ALU_WANT[i]);
        end
        trace_end("the Spade ALU agrees with isa::alu");
        $finish;
    end
endmodule
