`timescale 1ns/1ps
`include "trace.vh"
// The eight states of the phasor, not just its period.
//
// The bench that shipped with the phasor checked that the picture returns every eight frames -- and a
// *wrong* negation returns every eight frames too, because `3 - a` is as much a bijection as `2 - a`.
// It turned through states that are not phasors and the period check could not see it.
//
// So this asserts the orbit itself: start at one, and each turn must give the *next* eighth of a turn,
// with the coefficient that is plus one walking a0, a1, a2, a3 and then coming back negative. The
// encoding is biased by one -- zero is -1, one is 0, two is +1 -- and there is no three.
module tb_phasor;
    `include "trace.vh"

    reg [7:0] p = 8'h6a;            // (2,2,1,1)? no: 0x6a is (a0=2, a1=2, a2=1, a3=0) -- overridden below
    wire [7:0] turned;
    wire [2:0] state;

    wire [1:0] neg_plus, neg_zero, neg_minus;

    \crawdad::phasor::rotate  rot (.p_i(p), .output__(turned));
    \crawdad::phasor::index   idx (.p_i(p), .output__(state));
    \crawdad::phasor::negate  n1 (.biased_i(2'b10), .output__(neg_plus));
    \crawdad::phasor::negate  n2 (.biased_i(2'b01), .output__(neg_zero));
    \crawdad::phasor::negate  n3 (.biased_i(2'b00), .output__(neg_minus));

    integer errors = 0;
    integer step;

    // the coefficients of a state, as they should be: plus one is 2, zero is 1, minus one is 0
    // state k puts +1 in coefficient (k mod 4), negative after four turns
    function automatic [7:0] expected(input integer k);
        reg [1:0] c0, c1, c2, c3;
        begin
            c0 = 1; c1 = 1; c2 = 1; c3 = 1;
            case (k % 8)
                0: c0 = 2;
                1: c1 = 2;
                2: c2 = 2;
                3: c3 = 2;
                4: c0 = 0;
                5: c1 = 0;
                6: c2 = 0;
                default: c3 = 0;
            endcase
            expected = {c0, c1, c2, c3};
        end
    endfunction

    initial begin
        p = expected(0);
        for (step = 0; step < 17; step = step + 1) begin
            #1;
            if (p !== expected(step)) begin
                errors = errors + 1;
                $display("ERROR: step %0d is %02x, expected %02x", step, p, expected(step));
            end
            if (state !== (step % 8)) begin
                errors = errors + 1;
                $display("ERROR: step %0d indexes as %0d", step, state);
            end
            p = turned;
        end

        // and the negation on its own: plus one must become minus one, not zero
        #1;
        if (neg_plus !== 2'b00) begin errors = errors + 1; $display("ERROR: -(+) is %b, not minus one", neg_plus); end
        if (neg_zero !== 2'b01) begin errors = errors + 1; $display("ERROR: -(0) is %b, not zero", neg_zero); end
        if (neg_minus !== 2'b10) begin errors = errors + 1; $display("ERROR: -(-) is %b, not plus one", neg_minus); end

        $display("--- %0d errors over seventeen turns", errors);
        if (errors == 0)
            $display("RESULT: PASS - the phasor takes the eight states in order and the negation is 2 - a");
        else
            $display("RESULT: FAIL - %0d errors", errors);
        $finish;
    end
endmodule
