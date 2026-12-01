`timescale 1ns/1ps
// The hardware decoder against the table it was generated from.
//
// The vectors are generated too (riscv/bench/isa_vectors.vh), so this bench cannot describe an
// ISA the Rust side does not have: every legal word must decode to its row's tag, every word the
// table does not describe must come back Illegal, and the immediate of each format — field full
// of ones, sign and all — must be the pattern the ISA crate says it is.
`include "../bench/isa_vectors.vh"

module tb_isa;
    reg  [31:0] word = 0;
    // The tag width follows the table: Spade sizes the enum, and the vectors carry the count.
    wire [7:0]  tag;
    wire [31:0] imm;

    decode dut (.word_i(word), .output__(tag));
    immediate imm_dut (.word_i(word), .output__(imm));

    integer errors = 0;
    integer i;

    initial begin
        for (i = 0; i < ISA_LEGAL; i = i + 1) begin
            word = ISA_WORD[i];
            #1;
            if (tag !== ISA_TAG[i]) begin
                errors = errors + 1;
                $display("FAIL %08x decoded to tag %0d, table says %0d", word, tag, ISA_TAG[i]);
            end
        end

        for (i = 0; i < ISA_ILLEGAL; i = i + 1) begin
            word = ISA_BAD[i];
            #1;
            if (tag !== ISA_TAG_ILLEGAL) begin
                errors = errors + 1;
                $display("FAIL %08x should be Illegal, got tag %0d", word, tag);
            end
        end

        for (i = 0; i < ISA_FORMATS; i = i + 1) begin
            word = ISA_IMM_WORD[i];
            #1;
            if (imm !== ISA_IMM[i]) begin
                errors = errors + 1;
                $display("FAIL %08x immediate was %08x, table says %08x", word, imm, ISA_IMM[i]);
            end
        end

        if (errors == 0) begin
            $display("--- %0d legal, %0d illegal, %0d immediate words", ISA_LEGAL, ISA_ILLEGAL, ISA_FORMATS);
            $display("RESULT: PASS - the Spade decoder agrees with the ISA table");
        end else begin
            $display("RESULT: FAIL - %0d of %0d words disagreed", errors, ISA_LEGAL + ISA_ILLEGAL + ISA_FORMATS);
        end
        $finish;
    end
endmodule
