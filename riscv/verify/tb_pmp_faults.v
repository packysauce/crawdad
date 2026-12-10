`timescale 1ns/1ps
`include "../build/generated/bench/core_io.vh"
`include "trace.vh"

module tb_pmp_faults;
    `include "trace.vh"

    localparam [31:0] DATA_ADDRESS = 32'h0000_0400;
    localparam [31:0] FETCH_ADDRESS = 32'h0000_0100;
    localparam [31:0] HANDLER_ADDRESS = 32'h0000_0300;
    localparam [31:0] RESULT_ADDRESS = 32'h0000_0500;
    localparam [31:0] SENTINEL = 32'ha5a5_5a5a;

    reg clk = 0;
    always #1 clk = ~clk;
    reg rst = 1;
    reg ready = 0;
    reg [31:0] rdata = 0;
    wire [CORE_BITS-1:0] out;
    core dut (
        .clk_i(clk),
        .rst_i(rst),
        .ready_i(ready),
        .rdata_i(rdata),
        .irq_i(32'd0),
        .dbg_sel_i(5'b0),
        .output__(out)
    );

    wire req_valid = out[CORE_VALID_MSB:CORE_VALID_LSB];
    wire req_write = out[CORE_WRITE_MSB:CORE_WRITE_LSB];
    wire [31:0] req_addr = out[CORE_ADDR_MSB:CORE_ADDR_LSB];
    wire [31:0] req_wdata = out[CORE_WDATA_MSB:CORE_WDATA_LSB];
    wire [3:0] req_strb = out[CORE_STRB_MSB:CORE_STRB_LSB];
    reg [31:0] mem [0:1023];
    integer b;
    integer n;
    integer run;
    integer active_run;
    integer cycles;
    integer denied_transactions;
    integer denied_writes;
    integer handler_writes;
    integer trap_count;
    integer fault_pc;

    always @(posedge clk) begin
        ready <= req_valid && !rst;
        if (req_valid && !rst) begin
            rdata <= mem[req_addr[11:2]];
            if ((active_run != 2 && req_addr >= DATA_ADDRESS && req_addr < DATA_ADDRESS + 16)
                || (active_run == 2 && req_addr >= FETCH_ADDRESS && req_addr < FETCH_ADDRESS + 16))
                denied_transactions <= denied_transactions + 1;
            if (req_write) begin
                for (b = 0; b < 4; b = b + 1)
                    if (req_strb[b])
                        mem[req_addr[11:2]][b*8 +: 8] <= req_wdata[b*8 +: 8];
                if (req_addr >= RESULT_ADDRESS && req_addr < RESULT_ADDRESS + 20)
                    handler_writes <= handler_writes + 1;
                if ((active_run != 2 && req_addr >= DATA_ADDRESS && req_addr < DATA_ADDRESS + 16)
                    || (active_run == 2 && req_addr >= FETCH_ADDRESS && req_addr < FETCH_ADDRESS + 16))
                    denied_writes <= denied_writes + 1;
            end
        end
        if (out[CORE_TRAP_MSB:CORE_TRAP_LSB] && !rst)
            trap_count <= trap_count + 1;
    end

    task emit(input [31:0] insn);
        begin
            mem[n] = insn;
            n = n + 1;
        end
    endtask

    task load_value(input [4:0] rd, input [31:0] value);
        reg [31:0] upper;
        reg [31:0] lower;
        begin
            upper = (value + 32'h800) & 32'hffff_f000;
            lower = value & 32'hfff;
            emit(upper | (rd << 7) | 32'h37);
            emit((lower << 20) | (rd << 15) | (rd << 7) | 32'h13);
        end
    endtask

    task csr_write(input [11:0] csr);
        begin
            emit((csr << 20) | (2 << 15) | (1 << 12) | 32'h73);
        end
    endtask

    task csr_read(input [11:0] csr, input [4:0] rd);
        begin
            emit((csr << 20) | (rd << 7) | (2 << 12) | 32'h73);
        end
    endtask

    task store(input [4:0] rs2, input [4:0] rs1, input integer offset, input [2:0] funct3);
        reg [11:0] imm;
        begin
            imm = offset[11:0];
            emit(((imm >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | (funct3 << 12)
                 | ((imm & 31) << 7) | 32'h23);
        end
    endtask

    task build_program(input integer scenario);
        begin
            n = 0;
            load_value(1, DATA_ADDRESS);
            load_value(2, HANDLER_ADDRESS);
            csr_write(12'h305);
            load_value(2, 32'h101);
            csr_write(12'h3b0);
            if (scenario == 2) begin
                load_value(2, 32'h41);
                csr_write(12'h3b1);
                load_value(2, 32'h0000_9898);
            end else begin
                load_value(2, 32'h98);
            end
            csr_write(12'h3a0);
            if (scenario == 2) begin
                load_value(2, FETCH_ADDRESS);
                csr_write(12'h341);
                load_value(2, 32'h1880);
                csr_write(12'h300);
                fault_pc = FETCH_ADDRESS;
                emit(32'h3020_0073);
            end else if (scenario == 0 || scenario == 3 || scenario == 4) begin
                fault_pc = n * 4;
                emit((1 << 15) | ((scenario == 3 ? 0 : scenario == 4 ? 1 : 2) << 12)
                     | (3 << 7) | 32'h03);
            end else if (scenario == 1 || scenario == 5 || scenario == 6) begin
                load_value(2, 32'hdead_beef);
                fault_pc = n * 4;
                store(2, 1, 0, scenario == 5 ? 0 : scenario == 6 ? 1 : 2);
            end else begin
                $fatal(1, "unknown PMP fault scenario %0d", scenario);
            end
            emit(32'h0000_006f);

            n = HANDLER_ADDRESS[11:2];
            csr_read(12'h342, 4);
            csr_read(12'h343, 5);
            csr_read(12'h341, 6);
            csr_read(12'h300, 7);
            load_value(1, RESULT_ADDRESS);
            store(4, 1, 0, 2);
            store(5, 1, 4, 2);
            store(6, 1, 8, 2);
            store(7, 1, 12, 2);
            load_value(2, 1);
            store(2, 1, 16, 2);
            emit(32'h0000_006f);
        end
    endtask

    task initialize_run(input integer scenario);
        integer i;
        begin
            for (i = 0; i < 1024; i = i + 1)
                mem[i] = 32'h0000_006f;
            mem[DATA_ADDRESS[11:2]] = SENTINEL;
            mem[FETCH_ADDRESS[11:2]] = 32'h0000_006f;
            mem[RESULT_ADDRESS[11:2]] = 0;
            mem[RESULT_ADDRESS[11:2] + 1] = 0;
            mem[RESULT_ADDRESS[11:2] + 2] = 0;
            mem[RESULT_ADDRESS[11:2] + 3] = 0;
            mem[RESULT_ADDRESS[11:2] + 4] = 0;
            denied_transactions = 0;
            denied_writes = 0;
            handler_writes = 0;
            trap_count = 0;
            active_run = scenario;
            build_program(scenario);
        end
    endtask

    initial begin
        trace_begin("pmp_faults");
        for (run = 0; run < 7; run = run + 1) begin
            rst = 1;
            ready = 0;
            rdata = 0;
            initialize_run(run);
            repeat (4) @(negedge clk);
            rst = 0;
            cycles = 0;
            while (mem[RESULT_ADDRESS[11:2] + 4] != 1 && cycles < 3000) begin
                @(negedge clk);
                cycles = cycles + 1;
            end

            trace_case("handler", run, 0, mem[RESULT_ADDRESS[11:2] + 4], 1);
            trace_case("cause", run, 0, mem[RESULT_ADDRESS[11:2]],
                       run == 2 ? 1 : run == 1 || run == 5 || run == 6 ? 7 : 5);
            trace_case("tval", run, 0, mem[RESULT_ADDRESS[11:2] + 1],
                       run == 2 ? FETCH_ADDRESS : DATA_ADDRESS);
            trace_case("mepc", run, 0, mem[RESULT_ADDRESS[11:2] + 2],
                       run == 2 ? FETCH_ADDRESS : fault_pc);
            trace_case("mstatus", run, 0, mem[RESULT_ADDRESS[11:2] + 3],
                       run == 2 ? 32'h1880 : 32'h1800);
            trace_case("mstatus-mie", run, 0, mem[RESULT_ADDRESS[11:2] + 3] & 32'h8, 0);
            trace_case("mstatus-mpie", run, 0, (mem[RESULT_ADDRESS[11:2] + 3] >> 7) & 1,
                       run == 2 ? 1 : 0);
            trace_case("trap-count", run, 0, trap_count, 1);
            trace_case("denied-requests", run, 0, denied_transactions, 0);
            trace_case("denied-writes", run, 0, denied_writes, 0);
            trace_case("handler-writes", run, 0, handler_writes, 5);
            trace_case("protected-data", run, 0, mem[DATA_ADDRESS[11:2]], SENTINEL);
        end
        trace_end("denied PMP accesses trap without bus transactions");
        $finish;
    end
endmodule
