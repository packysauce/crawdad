// Generated from riscv/soc/src/views/bench.rs by the `machine` crate — do not edit.
//
// Where each field of the core's output sits. The struct it describes is `CoreOut` in
// `riscv/src/core.spade`; a field added there is a field added here and to the bench.

localparam CORE_BITS = 483;

localparam CORE_VALID_MSB = 482;
localparam CORE_VALID_LSB = 482;
localparam CORE_WRITE_MSB = 481;
localparam CORE_WRITE_LSB = 481;
localparam CORE_ADDR_MSB = 480;
localparam CORE_ADDR_LSB = 449;
localparam CORE_WDATA_MSB = 448;
localparam CORE_WDATA_LSB = 417;
localparam CORE_STRB_MSB = 416;
localparam CORE_STRB_LSB = 413;
localparam CORE_TRAP_MSB = 412;
localparam CORE_TRAP_LSB = 412;
localparam CORE_HALTED_MSB = 411;
localparam CORE_HALTED_LSB = 411;
localparam CORE_PC_MSB = 410;
localparam CORE_PC_LSB = 379;
localparam CORE_DBG_MSB = 378;
localparam CORE_DBG_LSB = 347;
localparam CORE_RVFI_VALID_MSB = 346;
localparam CORE_RVFI_VALID_LSB = 346;
localparam CORE_RVFI_ORDER_MSB = 345;
localparam CORE_RVFI_ORDER_LSB = 314;
localparam CORE_RVFI_INSN_MSB = 313;
localparam CORE_RVFI_INSN_LSB = 282;
localparam CORE_RVFI_TRAP_MSB = 281;
localparam CORE_RVFI_TRAP_LSB = 281;
localparam CORE_RVFI_HALT_MSB = 280;
localparam CORE_RVFI_HALT_LSB = 280;
localparam CORE_RVFI_INTR_MSB = 279;
localparam CORE_RVFI_INTR_LSB = 279;
localparam CORE_RVFI_PC_RDATA_MSB = 278;
localparam CORE_RVFI_PC_RDATA_LSB = 247;
localparam CORE_RVFI_PC_WDATA_MSB = 246;
localparam CORE_RVFI_PC_WDATA_LSB = 215;
localparam CORE_RVFI_RS1_ADDR_MSB = 214;
localparam CORE_RVFI_RS1_ADDR_LSB = 210;
localparam CORE_RVFI_RS2_ADDR_MSB = 209;
localparam CORE_RVFI_RS2_ADDR_LSB = 205;
localparam CORE_RVFI_RS1_RDATA_MSB = 204;
localparam CORE_RVFI_RS1_RDATA_LSB = 173;
localparam CORE_RVFI_RS2_RDATA_MSB = 172;
localparam CORE_RVFI_RS2_RDATA_LSB = 141;
localparam CORE_RVFI_RD_ADDR_MSB = 140;
localparam CORE_RVFI_RD_ADDR_LSB = 136;
localparam CORE_RVFI_RD_WDATA_MSB = 135;
localparam CORE_RVFI_RD_WDATA_LSB = 104;
localparam CORE_RVFI_MEM_ADDR_MSB = 103;
localparam CORE_RVFI_MEM_ADDR_LSB = 72;
localparam CORE_RVFI_RMASK_MSB = 71;
localparam CORE_RVFI_RMASK_LSB = 68;
localparam CORE_RVFI_WMASK_MSB = 67;
localparam CORE_RVFI_WMASK_LSB = 64;
localparam CORE_RVFI_MEM_RDATA_MSB = 63;
localparam CORE_RVFI_MEM_RDATA_LSB = 32;
localparam CORE_RVFI_MEM_WDATA_MSB = 31;
localparam CORE_RVFI_MEM_WDATA_LSB = 0;
