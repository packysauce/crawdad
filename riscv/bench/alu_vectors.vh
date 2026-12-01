// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit.
//
// Every operator against every operand pair. The answers come from `isa::alu`, which is
// also what the simulator executes, so this is a differential test.

localparam ALU_OPS = 10;
localparam ALU_CASES = 98;

localparam [4-1:0] ALU_OP [0:ALU_CASES-1] = '{
    4'd0, 4'd0, 4'd0, 4'd1, 4'd1, 4'd2, 4'd2, 4'd3, 4'd3, 4'd4, 4'd4, 4'd5, 4'd6, 4'd6, 4'd7, 4'd7, 4'd8, 4'd9, 4'd0, 4'd0, 4'd0, 4'd0, 4'd0, 4'd0, 4'd0, 4'd0, 4'd1, 4'd1, 4'd1, 4'd1, 4'd1, 4'd1, 4'd1, 4'd1, 4'd2, 4'd2, 4'd2, 4'd2, 4'd2, 4'd2, 4'd2, 4'd2, 4'd3, 4'd3, 4'd3, 4'd3, 4'd3, 4'd3, 4'd3, 4'd3, 4'd4, 4'd4, 4'd4, 4'd4, 4'd4, 4'd4, 4'd4, 4'd4, 4'd5, 4'd5, 4'd5, 4'd5, 4'd5, 4'd5, 4'd5, 4'd5, 4'd6, 4'd6, 4'd6, 4'd6, 4'd6, 4'd6, 4'd6, 4'd6, 4'd7, 4'd7, 4'd7, 4'd7, 4'd7, 4'd7, 4'd7, 4'd7, 4'd8, 4'd8, 4'd8, 4'd8, 4'd8, 4'd8, 4'd8, 4'd8, 4'd9, 4'd9, 4'd9, 4'd9, 4'd9, 4'd9, 4'd9, 4'd9
};
localparam [31:0] ALU_A [0:ALU_CASES-1] = '{
    32'h00000000, 32'hffffffff, 32'h7fffffff, 32'h00000005, 32'h00000000, 32'h00000001, 32'h00000001, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'h00000001, 32'h0000ff00, 32'h80000000, 32'hffffffff, 32'h80000000, 32'hffffffff, 32'h0000f000, 32'h0000ff00, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef, 32'h00000000, 32'h00000007, 32'h00000001, 32'hffffffff, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'hdeadbeef
};
localparam [31:0] ALU_B [0:ALU_CASES-1] = '{
    32'h00000000, 32'h00000001, 32'h00000001, 32'h00000007, 32'h00000001, 32'h0000001f, 32'h00000020, 32'h7fffffff, 32'h80000000, 32'h7fffffff, 32'h00000002, 32'h00000ff0, 32'h00000004, 32'h00000020, 32'h00000004, 32'h0000001f, 32'h0000000f, 32'h00000ff0, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f, 32'h00000000, 32'h00000021, 32'h0000001f, 32'h00000001, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'h0f0f0f0f
};
localparam [31:0] ALU_WANT [0:ALU_CASES-1] = '{
    32'h00000000, 32'h00000000, 32'h80000000, 32'hfffffffe, 32'hffffffff, 32'h80000000, 32'h00000001, 32'h00000001, 32'h00000000, 32'h00000000, 32'h00000001, 32'h0000f0f0, 32'h08000000, 32'hffffffff, 32'hf8000000, 32'hffffffff, 32'h0000f00f, 32'h00000f00, 32'h00000000, 32'h00000028, 32'h00000020, 32'h00000000, 32'h7fffffff, 32'h7ffffffe, 32'h00000000, 32'hedbccdfe, 32'h00000000, 32'hffffffe6, 32'hffffffe2, 32'hfffffffe, 32'h80000001, 32'h80000000, 32'h00000000, 32'hcf9eafe0, 32'h00000000, 32'h0000000e, 32'h80000000, 32'hfffffffe, 32'h00000000, 32'h80000000, 32'h80000000, 32'hdf778000, 32'h00000000, 32'h00000001, 32'h00000001, 32'h00000001, 32'h00000001, 32'h00000000, 32'h00000000, 32'h00000001, 32'h00000000, 32'h00000001, 32'h00000001, 32'h00000000, 32'h00000001, 32'h00000001, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000026, 32'h0000001e, 32'hfffffffe, 32'h7fffffff, 32'h80000000, 32'h00000000, 32'hd1a2b1e0, 32'h00000000, 32'h00000003, 32'h00000000, 32'h7fffffff, 32'h00000001, 32'h00000000, 32'h80000000, 32'h0001bd5b, 32'h00000000, 32'h00000003, 32'h00000000, 32'hffffffff, 32'hffffffff, 32'h00000000, 32'h80000000, 32'hffffbd5b, 32'h00000000, 32'h00000027, 32'h0000001f, 32'hffffffff, 32'hffffffff, 32'hffffffff, 32'h80000000, 32'hdfafbfef, 32'h00000000, 32'h00000001, 32'h00000001, 32'h00000001, 32'h80000000, 32'h7fffffff, 32'h80000000, 32'h0e0d0e0f
};

// A trace that names the operator is worth the eight bytes. Taken from the table, so it
// cannot name an operator that is not there.
function automatic [8*10-1:0] alu_name(input [4-1:0] which);
    case (which)
        0: alu_name = "add       ";
        1: alu_name = "sub       ";
        2: alu_name = "sll       ";
        3: alu_name = "slt       ";
        4: alu_name = "sltu      ";
        5: alu_name = "xor       ";
        6: alu_name = "srl       ";
        7: alu_name = "sra       ";
        8: alu_name = "or        ";
        9: alu_name = "and       ";
        default: alu_name = "?         ";
    endcase
endfunction
