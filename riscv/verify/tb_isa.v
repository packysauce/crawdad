`timescale 1ns/1ps
// The hardware decoder against the table it was generated from.
//
// The vectors are generated too (riscv/bench/isa_vectors.vh), so this bench cannot describe an
// ISA the Rust side does not have: every legal word must decode to its row's tag, every word the
// table does not describe must come back Illegal, and the immediate of each format — field full
// of ones, sign and all — must be the pattern the ISA crate says it is.
`include "../build/generated/bench/isa_vectors.vh"
`include "trace.vh"

module tb_isa;
    reg  [31:0] word = 0;
    // The tag width follows the table: Spade sizes the enum, and the vectors carry the count.
    wire [7:0]  tag;
    wire [31:0] imm;

    decode dut (.word_i(word), .output__(tag));
    immediate imm_dut (.word_i(word), .output__(imm));

    integer i;

    initial begin
        trace_begin("isa");
        for (i = 0; i < ISA_LEGAL; i = i + 1) begin
            word = ISA_WORD[i];
            #1;
            trace_case("tag", word, 0, tag, ISA_TAG[i]);
        end

        for (i = 0; i < ISA_ILLEGAL; i = i + 1) begin
            word = ISA_BAD[i];
            #1;
            trace_case("illegal", word, 0, tag, ISA_TAG_ILLEGAL);
        end

        for (i = 0; i < ISA_FORMATS; i = i + 1) begin
            word = ISA_IMM_WORD[i];
            #1;
            trace_case("immediate", word, 0, imm, ISA_IMM[i]);
        end

        trace_end("the Spade decoder agrees with the ISA table");
        $finish;
    end
endmodule
