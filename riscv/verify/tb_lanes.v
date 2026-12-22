`timescale 1ns/1ps
// The memory byte lanes against the simulator's own memory.
//
// The vectors are generated (lanes_vectors.vh): a store's expected word is what `Ram` holds
// after the write, a load's expected value is what `Ram` answers at that address, and the
// access shape's byte lanes are the bytes the simulator touched. Misaligned rows appear only
// in the access list, where the flag is the contract — a misaligned access never issues.
//
// +VERBOSE prints every case; +TRACEFILE=<path> records them.
`include "../build/generated/bench/lanes_vectors.vh"
`include "../build/generated/bench/lanes_io.vh"
`include "trace.vh"

module tb_lanes;
    reg [LANES_OP_WIDTH-1:0] op = 0;
    reg [31:0] addr = 0;
    reg [31:0] value = 0;

    wire [LANES_ACCESS_BITS-1:0] acc;
    wire [LANES_STORE_BITS-1:0] sto;
    wire [31:0] ld;

    access_shape acc_dut (.op_i(op), .addr_i(addr), .output__(acc));
    store_lanes sto_dut (.op_i(op), .addr_i(addr), .rs2_i(value), .output__(sto));
    load_lanes ld_dut (.op_i(op), .addr_i(addr), .rdata_i(value), .output__(ld));

    wire [31:0] acc_bits = acc[LANES_ACCESS_BITS_MSB:LANES_ACCESS_BITS_LSB];
    wire [3:0]  acc_lanes = acc[LANES_ACCESS_LANES_MSB:LANES_ACCESS_LANES_LSB];
    wire        acc_mis = acc[LANES_ACCESS_MISALIGNED_MSB];
    wire [2:0]  acc_size = acc[LANES_ACCESS_SIZE_MSB:LANES_ACCESS_SIZE_LSB];
    wire        acc_store = acc[LANES_ACCESS_STORE_MSB];

    wire [31:0] sto_data = sto[LANES_STORE_DATA_MSB:LANES_STORE_DATA_LSB];
    wire [3:0]  sto_strb = sto[LANES_STORE_STRB_MSB:LANES_STORE_STRB_LSB];

    integer i;
    reg [31:0] applied;
    integer b;

    initial begin
        trace_begin("lanes");

        // The access shape: every op at every lane, aligned or not.
        for (i = 0; i < LANES_ACCESS; i = i + 1) begin
            op = LANES_A_OP[i];
            addr = LANES_A_ADDR[i];
            #1;
            trace_case("bits", addr, op, acc_bits, LANES_A_BITS[i]);
            trace_case("lanes", addr, op, {28'h0, acc_lanes}, {28'h0, LANES_A_LANES[i]});
            trace_case("misaligned", addr, op, {31'h0, acc_mis}, LANES_A_MIS[i]);
            trace_case("size", addr, op, {29'h0, acc_size}, {29'h0, LANES_A_SIZE[i]});
            trace_case("store", addr, op, {31'h0, acc_store}, LANES_A_STORE[i]);
        end

        // A store's effect: apply the unit's (data, strb) to a word of 0xa5 — the same shape
        // the bench-side memories use — and compare with what the simulator's memory holds
        // afterwards. A value in the wrong lane cannot agree with the right answer.
        for (i = 0; i < LANES_STORES; i = i + 1) begin
            op = LANES_S_OP[i];
            addr = LANES_S_ADDR[i];
            value = 32'h89ab_cdef;
            #1;
            applied = 32'ha5a5_a5a5;
            for (b = 0; b < 4; b = b + 1)
                if (sto_strb[b]) applied[b*8 +: 8] = sto_data[b*8 +: 8];
            trace_case("store_effect", addr, op, applied, LANES_S_WORD[i]);
            trace_case("store_strb", addr, op, {28'h0, sto_strb}, {28'h0, LANES_S_STRB[i]});
        end

        // A load's value: what the simulator answers at that address, given the aligned word
        // the bus would have delivered.
        for (i = 0; i < LANES_LOADS; i = i + 1) begin
            op = LANES_L_OP[i];
            addr = LANES_L_ADDR[i];
            value = LANES_L_RDATA[i];
            #1;
            trace_case("load_value", addr, op, ld, LANES_L_VALUE[i]);
        end

        trace_end("the lane unit agrees with the simulator's own memory");
        $finish;
    end
endmodule
