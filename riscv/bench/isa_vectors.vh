// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit.
//
// One word per instruction, with the Spade tag it must decode to.

localparam ISA_LEGAL = 66;

// {word, tag}
localparam [31:0] ISA_WORD [0:ISA_LEGAL-1] = '{
    32'h000100b7,
    32'h00010097,
    32'h000100ef,
    32'h000100e7,
    32'h000100e3,
    32'h000110e3,
    32'h000140e3,
    32'h000150e3,
    32'h000160e3,
    32'h000170e3,
    32'h00010083,
    32'h00011083,
    32'h00012083,
    32'h00014083,
    32'h00015083,
    32'h000100a3,
    32'h000110a3,
    32'h000120a3,
    32'h00010093,
    32'h00011093,
    32'h00012093,
    32'h00013093,
    32'h00014093,
    32'h00015093,
    32'h00016093,
    32'h00017093,
    32'h40015093,
    32'h000100b3,
    32'h000110b3,
    32'h000120b3,
    32'h000130b3,
    32'h000140b3,
    32'h000150b3,
    32'h000160b3,
    32'h000170b3,
    32'h020100b3,
    32'h020110b3,
    32'h020120b3,
    32'h020130b3,
    32'h020140b3,
    32'h020150b3,
    32'h020160b3,
    32'h020170b3,
    32'h400100b3,
    32'h400150b3,
    32'h000120af,
    32'h100120af,
    32'h180120af,
    32'h080120af,
    32'h200120af,
    32'h400120af,
    32'h600120af,
    32'h800120af,
    32'ha00120af,
    32'hc00120af,
    32'he00120af,
    32'h0001008f,
    32'h000100f3,
    32'h001100f3,
    32'h340110f3,
    32'h340120f3,
    32'h340130f3,
    32'h340150f3,
    32'h340160f3,
    32'h340170f3,
    32'h302100f3
};

localparam [7:0] ISA_TAG [0:ISA_LEGAL-1] = '{
    8'd0, 8'd1, 8'd2, 8'd3, 8'd4, 8'd5, 8'd6, 8'd7, 8'd8, 8'd9, 8'd10, 8'd11, 8'd12, 8'd13, 8'd14, 8'd15, 8'd16, 8'd17, 8'd18, 8'd19, 8'd20, 8'd21, 8'd22, 8'd23, 8'd24, 8'd25, 8'd26, 8'd27, 8'd28, 8'd29, 8'd30, 8'd31, 8'd32, 8'd33, 8'd34, 8'd35, 8'd36, 8'd37, 8'd38, 8'd39, 8'd40, 8'd41, 8'd42, 8'd43, 8'd44, 8'd45, 8'd46, 8'd47, 8'd48, 8'd49, 8'd50, 8'd51, 8'd52, 8'd53, 8'd54, 8'd55, 8'd56, 8'd57, 8'd58, 8'd59, 8'd60, 8'd61, 8'd62, 8'd63, 8'd64, 8'd65
};

localparam ISA_ILLEGAL = 4;
localparam [31:0] ISA_BAD [0:ISA_ILLEGAL-1] = '{
    32'h00000002, 32'hffffffff, 32'h00000000, 32'h00000000
};
localparam [7:0] ISA_TAG_ILLEGAL = 66;

// One word per opcode class with the immediate field full of ones, and what that field
// means once extended. Half of these are not legal instructions on purpose.
localparam ISA_FORMATS = 12;
localparam [31:0] ISA_IMM_WORD [0:ISA_FORMATS-1] = '{
    // lui and its class
    32'hfffff037,
    // auipc and its class
    32'hfffff017,
    // jal and its class
    32'hfffff06f,
    // jalr and its class
    32'hfff00067,
    // beq and its class
    32'hfe000fe3,
    // lb and its class
    32'hfff00003,
    // sb and its class
    32'hfe000fa3,
    // addi and its class
    32'hfff00013,
    // add and its class
    32'h00000033,
    // amoadd.w and its class
    32'h0000002f,
    // fence and its class
    32'hfff0000f,
    // ecall and its class
    32'hfff00073
};
localparam [31:0] ISA_IMM [0:ISA_FORMATS-1] = '{
    32'hfffff000, 32'hfffff000, 32'hfffffffe, 32'hffffffff, 32'hfffffffe, 32'hffffffff, 32'hffffffff, 32'hffffffff, 32'h00000000, 32'h00000000, 32'hffffffff, 32'hffffffff
};
