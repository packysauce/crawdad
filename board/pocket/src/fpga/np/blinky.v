// The smallest thing nextpnr-mistral can be asked to place: a counter on the
// Pocket's video pads. No Altera IP, no PLL, no framework -- those are what
// stop yosys at the door, and this design exists to test the toolchain rather
// than to boot. Pins are the real Pocket ones, so a plausible bitstream from
// this could be flashed later.
module blinky (
    input  wire       clk_74a,
    output wire [3:0] scal_vid,
    output wire       scal_de,
    output wire       scal_hs,
    output wire       scal_vs
);

    reg [23:0] cnt = 24'd0;

    always @(posedge clk_74a)
        cnt <= cnt + 24'd1;

    assign scal_vid = cnt[23:20];
    assign scal_de  = cnt[9];
    assign scal_hs  = cnt[3];
    assign scal_vs  = cnt[16];

endmodule
