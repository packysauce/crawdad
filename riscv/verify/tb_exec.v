`timescale 1ns/1ps
// The generated core against the simulator, instruction for instruction.
//
// The program and the register file it must end with are both generated (exec_vectors.vh): the
// words are `Instr` values encoded by the ISA crate, and the expected registers come from running
// that program in `riscv/isa`. So this bench can only pass if the generated arithmetic, the
// generated immediate extraction and the simulator all mean the same thing.
//
// The register file lives here for now — it is the harness's, not the core's — and it keeps x0
// at zero the way the hardware will.
//
// +VERBOSE prints a line per instruction.
`include "../bench/exec_vectors.vh"

module tb_exec;
    reg  [31:0] word = 0;
    reg  [31:0] pc = 0;
    reg  [31:0] rs1 = 0;
    reg  [31:0] rs2 = 0;
    wire [EXEC_WIDTH-1:0] out;

    exec dut (.word_i(word), .pc_i(pc), .rs1_i(rs1), .rs2_i(rs2), .output__(out));

    reg [31:0] regs [0:31];
    reg [31:0] rd_index;
    reg [31:0] next_pc;
    reg        writes;
    reg [31:0] value;

    integer errors = 0;
    integer i;
    reg verbose;

    initial begin
        verbose = $test$plusargs("VERBOSE");
        for (i = 0; i < 32; i = i + 1) regs[i] = 32'h0;

        for (i = 0; i < EXEC_WORDS; i = i + 1) begin
            word = EXEC_PROGRAM[i];
            pc   = i * 4;
            rs1  = regs[(word >> 15) & 5'h1f];
            rs2  = regs[(word >> 20) & 5'h1f];
            #1;

            next_pc = out[EXEC_NEXT_MSB:EXEC_NEXT_LSB];
            writes  = out[EXEC_WRITE_MSB];
            rd_index = out[EXEC_RD_MSB:EXEC_RD_LSB];
            value   = out[EXEC_VALUE_MSB:EXEC_VALUE_LSB];

            if (verbose)
                $display("  %08x pc=%0d rd=x%0d <= %08x next=%0d %s",
                         word, pc, rd_index, value, next_pc, writes ? "writes" : "retires");

            if (next_pc !== pc + 4) begin
                errors = errors + 1;
                $display("FAIL word %0d: next was %0d, expected %0d", i, next_pc, pc + 4);
            end
            if (writes) begin
                if (rd_index != 0) regs[rd_index] = value;
            end
            regs[0] = 32'h0;
        end

        for (i = 0; i < 32; i = i + 1) begin
            if (regs[i] !== EXEC_WANT[i]) begin
                errors = errors + 1;
                $display("FAIL x%0d = %08x, the simulator ends with %08x",
                         i, regs[i], EXEC_WANT[i]);
            end
        end

        if (errors == 0) begin
            $display("--- %0d instructions, 32 registers", EXEC_WORDS);
            $display("RESULT: PASS - the generated core ends where the simulator does");
        end else begin
            $display("RESULT: FAIL - %0d disagreements", errors);
        end
        $finish;
    end
endmodule
