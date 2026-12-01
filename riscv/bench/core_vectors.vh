// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit.
//
// A program with memory in it, and the state `riscv/isa` ends with after running it:
// every register, and the words it stored. The bench runs the same words through the
// core and compares both.

localparam CORE_WORDS = 16;
localparam CORE_DATA = 32'h00000400;
localparam [31:0] CORE_PROGRAM [0:CORE_WORDS-1] = '{
    32'h40000093, 32'h12300113, 32'h0020a023, 32'h07f00193, 32'h00308223, 32'h0040c203, 32'h00408283, 32'hfff00313, 32'h006082a3, 32'h00508383, 32'h0050c403, 32'h0000a483, 32'h00909423, 32'h00809503, 32'h0080d583, 32'h0040a603
};

localparam CORE_MEM_WORDS = 16;
localparam [31:0] CORE_MEM [0:CORE_MEM_WORDS-1] = '{
    32'h00000123, 32'h0000ff7f, 32'h00000123, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000
};

localparam [31:0] CORE_WANT [0:31] = '{
    32'h00000000, 32'h00000400, 32'h00000123, 32'h0000007f, 32'h0000007f, 32'h0000007f, 32'hffffffff, 32'hffffffff, 32'h000000ff, 32'h00000123, 32'h00000123, 32'h00000123, 32'h0000ff7f, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000
};
