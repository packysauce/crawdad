`timescale 1ns/1ps
// The generated ALU against the arithmetic the simulator executes.
//
// The vectors are generated (riscv/bench/alu_vectors.vh) from `isa::alu`, which is the function
// `Cpu::step` calls — so this is a differential test and not a second opinion. Every operator is
// tried against every operand pair, and the pairs are corners: a shift past thirty-one, an
// overflow into the sign bit, an operand that is nothing but the sign bit.
//
// Run with +VERBOSE to see every case; failures always print, operator named.
`include "../bench/alu_vectors.vh"

module tb_alu;
    reg  [3:0]  op = 0;
    reg  [31:0] a = 0;
    reg  [31:0] b = 0;
    wire [31:0] y;

    alu dut (.op_i(op), .a_i(a), .b_i(b), .output__(y));

    integer errors = 0;
    integer i;
    reg verbose;

    initial begin
        verbose = $test$plusargs("VERBOSE");
        for (i = 0; i < ALU_CASES; i = i + 1) begin
            op = ALU_OP[i];
            a  = ALU_A[i];
            b  = ALU_B[i];
            #1;
            if (verbose)
                $display("  op=%0d %0s %08x %08x -> %08x", op, alu_name(ALU_OP[i]), a, b, y);
            if (y !== ALU_WANT[i]) begin
                errors = errors + 1;
                if (errors <= 5)
                    $display("FAIL %0s(%08x, %08x) = %08x, isa says %08x",
                             alu_name(ALU_OP[i]), a, b, y, ALU_WANT[i]);
            end
        end

        if (errors == 0) begin
            $display("--- %0d operators, %0d cases", ALU_OPS, ALU_CASES);
            $display("RESULT: PASS - the Spade ALU agrees with isa::alu");
        end else begin
            $display("RESULT: FAIL - %0d of %0d cases disagreed", errors, ALU_CASES);
        end
        $finish;
    end
endmodule
