`timescale 1ns/1ps
// Just the CPU, against a memory that always answers at once.
//
// If this prints "Hi" then the CPU and the shim are fine and the bus's handshake is what is
// wrong; if it does not, the problem is below the bus.
module tb_cpu;
    reg clk = 0;
    reg resetn = 0;
    always #5 clk = ~clk;

    wire        trap;
    wire        mem_valid, mem_instr;
    wire        mem_ready = mem_valid;          // answers the same cycle
    wire [31:0] mem_addr, mem_wdata, mem_rdata;
    wire [3:0]  mem_wstrb;

    reg [31:0] mem [0:1023];
    wire [31:0] word_at = mem[mem_addr[11:2]];
    assign mem_rdata = word_at;

    picorv32_core cpu (
        .clk_i(clk), .resetn_i(resetn), .trap_o(trap),
        .mem_valid_o(mem_valid), .mem_instr_o(mem_instr), .mem_ready_i(mem_ready),
        .mem_addr_o(mem_addr), .mem_wdata_o(mem_wdata), .mem_wstrb_o(mem_wstrb),
        .mem_rdata_i(mem_rdata), .irq_i(1'b0)
    );

    always @(posedge clk) if (mem_valid && mem_wstrb != 0) begin
        case (mem_addr)
            32'h8000_0000: $display("CONSOLE %c", mem_wdata[7:0]);
            32'h8000_1000: $display("EXIT %0d", mem_wdata[7:0]);
            default: mem[mem_addr[11:2]] <= mem_wdata;
        endcase
    end

    initial begin
        mem[0] = 32'h800000B7; // lui  x1, 0x80000
        mem[1] = 32'h04800113; // addi x2, x0, 'H'
        mem[2] = 32'h00208023; // sb   x2, 0(x1)
        mem[3] = 32'h06900113; // addi x2, x0, 'i'
        mem[4] = 32'h00208023; // sb   x2, 0(x1)
        mem[5] = 32'h00A00113; // addi x2, x0, '\n'
        mem[6] = 32'h00208023; // sb   x2, 0(x1)
        mem[7] = 32'h800010B7; // lui  x1, 0x80001
        mem[8] = 32'h00008023; // sb   x0, 0(x1)
        mem[9] = 32'h00000063; // beq  x0, x0, 0
        repeat (3) @(negedge clk);
        resetn = 1;
        repeat (200) @(negedge clk);
        $display("RESULT: done, trap=%b", trap);
        $finish;
    end
endmodule
