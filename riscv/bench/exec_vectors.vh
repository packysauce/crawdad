// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit.
//
// A program, and the register file `riscv/isa` ends with after running it. The bench runs
// the same words through the generated core and compares every register.

localparam EXEC_WORDS = 12;
localparam [31:0] EXEC_PROGRAM [0:EXEC_WORDS-1] = '{
    32'h00500093, 32'h00700113, 32'h123451b7, 32'h00208233, 32'h401202b3, 32'h00527333, 32'h0022e3b3, 32'h00734433, 32'h001124b3, 32'h0020b533, 32'h00409593, 32'h4025d613
};

localparam EXEC_VALUE_MSB = 31;
localparam EXEC_VALUE_LSB = 0;
localparam EXEC_RD_MSB = 36;
localparam EXEC_RD_LSB = 32;
localparam EXEC_WRITE_MSB = 37;
localparam EXEC_WRITE_LSB = 37;
localparam EXEC_NEXT_MSB = 69;
localparam EXEC_NEXT_LSB = 38;
localparam EXEC_WIDTH = 70;

localparam [31:0] EXEC_WANT [0:31] = '{
    32'h00000000, 32'h00000005, 32'h00000007, 32'h12345000, 32'h0000000c, 32'h00000007, 32'h00000004, 32'h00000007, 32'h00000003, 32'h00000000, 32'h00000001, 32'h00000050, 32'h00000014, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000, 32'h00000000
};
