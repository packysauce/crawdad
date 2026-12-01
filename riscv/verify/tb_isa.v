`timescale 1ns/1ps
// The hardware decoder against the table it was generated from.
//
// The vectors are generated too (riscv/bench/isa_vectors.vh), so this bench cannot describe an
// ISA the Rust side does not have: every legal word must decode to its row's tag, and every
// word the table does not describe must come back Illegal.
`include "../bench/isa_vectors.vh"

module tb_isa;
    reg  [31:0] word = 0;
    // The tag width follows the table: Spade sizes the enum, and the vectors carry the count.
    wire [7:0]  tag;

    decode dut (.word_i(word), .output__(tag));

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

        if (errors == 0) begin
            $display("--- %0d legal and %0d illegal words", ISA_LEGAL, ISA_ILLEGAL);
            $display("RESULT: PASS - the Spade decoder agrees with the ISA table");
        end else begin
            $display("RESULT: FAIL - %0d of %0d words disagreed", errors, ISA_LEGAL + ISA_ILLEGAL);
        end
        $finish;
    end
endmodule
