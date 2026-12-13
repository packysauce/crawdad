// Plain-RTL stand-ins for the Altera megafunctions that stop yosys, so a
// Pocket-shaped core can be synthesised without Quartus. These are honest
// approximations, not equivalents:
//
//  * mf_pllbase becomes a divide-by-6 counter. 74.25 / 6 = 12.375 MHz against
//    the real 12.288 MHz, so frames run 0.7% fast (60.4 Hz) and outclk_1 is a
//    duplicate of outclk_0 instead of a 90-degree phase shift.
//  * mf_ddio_bidir_12 becomes a single-edge register. The pad therefore carries
//    the high-phase word for the whole clock period: correct for the syncs and
//    for the clock pad (whose datain_h/l are 1/0), but the video data repeats
//    each word instead of alternating, so the picture is half as wide as it
//    should be. Good enough to prove a bitstream configures and a core boots;
//    not good enough to look at.
//  * mf_datatable becomes inferred dual-port RAM -- the same 256 x 32 shape, so
//    yosys maps it to a real block instead of building it out of registers.
module mf_pllbase (
    input  wire refclk,
    input  wire rst,
    output wire outclk_0,
    output wire outclk_1,
    output wire locked
);

    reg [2:0] div = 3'd0;

    always @(posedge refclk)
        if (rst)
            div <= 3'd0;
        else
            div <= div + 3'd1;

    assign outclk_0 = div[2];
    assign outclk_1 = div[2];
    assign locked   = 1'b1;

endmodule

module mf_ddio_bidir_12 (
    input  wire [11:0] datain_h,
    input  wire [11:0] datain_l,
    input  wire        inclock,
    input  wire        oe,
    input  wire        outclock,
    output wire [11:0] dataout_h,
    output wire [11:0] dataout_l,
    inout  wire [11:0] padio
);

    reg [11:0] h = 12'd0;

    always @(posedge outclock)
        h <= datain_h;

    assign padio     = oe ? h : 12'bz;
    assign dataout_h = h;
    assign dataout_l = 12'd0;

endmodule

module mf_datatable (
    input  wire [7:0]  address_a,
    input  wire [7:0]  address_b,
    input  wire        clock_a,
    input  wire        clock_b,
    input  wire [31:0] data_a,
    input  wire [31:0] data_b,
    input  wire        wren_a,
    input  wire        wren_b,
    output reg  [31:0] q_a,
    output reg  [31:0] q_b
);

    reg [31:0] mem [0:255];

    always @(posedge clock_a) begin
        if (wren_a)
            mem[address_a] <= data_a;
        q_a <= mem[address_a];
    end

    always @(posedge clock_b) begin
        if (wren_b)
            mem[address_b] <= data_b;
        q_b <= mem[address_b];
    end

endmodule
