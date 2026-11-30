// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit.
//
// One word per instruction, with the Spade tag it must decode to.

localparam ISA_LEGAL = 48;

// {word, tag}
localparam [31:0] ISA_WORD [0:ISA_LEGAL-1] = '{
    32'h001100b7,
    32'h00110097,
    32'h001100ef,
    32'h001100e7,
    32'h001100e3,
    32'h001110e3,
    32'h001140e3,
    32'h001150e3,
    32'h001160e3,
    32'h001170e3,
    32'h00110083,
    32'h00111083,
    32'h00112083,
    32'h00114083,
    32'h00115083,
    32'h001100a3,
    32'h001110a3,
    32'h001120a3,
    32'h00110093,
    32'h00112093,
    32'h00113093,
    32'h00114093,
    32'h00116093,
    32'h00117093,
    32'h00111093,
    32'h00115093,
    32'h40115093,
    32'h001100b3,
    32'h401100b3,
    32'h001110b3,
    32'h001120b3,
    32'h001130b3,
    32'h001140b3,
    32'h001150b3,
    32'h401150b3,
    32'h001160b3,
    32'h001170b3,
    32'h021100b3,
    32'h021110b3,
    32'h021120b3,
    32'h021130b3,
    32'h021140b3,
    32'h021150b3,
    32'h021160b3,
    32'h021170b3,
    32'h0011008f,
    32'h000100f3,
    32'h001100f3
};

localparam [7:0] ISA_TAG [0:ISA_LEGAL-1] = '{
    8'd0, 8'd1, 8'd2, 8'd3, 8'd4, 8'd5, 8'd6, 8'd7, 8'd8, 8'd9, 8'd10, 8'd11, 8'd12, 8'd13, 8'd14, 8'd15, 8'd16, 8'd17, 8'd18, 8'd19, 8'd20, 8'd21, 8'd22, 8'd23, 8'd24, 8'd25, 8'd26, 8'd27, 8'd28, 8'd29, 8'd30, 8'd31, 8'd32, 8'd33, 8'd34, 8'd35, 8'd36, 8'd37, 8'd38, 8'd39, 8'd40, 8'd41, 8'd42, 8'd43, 8'd44, 8'd45, 8'd46, 8'd47
};

localparam ISA_ILLEGAL = 4;
localparam [31:0] ISA_BAD [0:ISA_ILLEGAL-1] = '{
    32'h00000002, 32'hffffffff, 32'h00000000, 32'h00000000
};
localparam [7:0] ISA_TAG_ILLEGAL = 48;
