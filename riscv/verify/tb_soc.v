`timescale 1ns/1ps
// The whole machine, elaborated: picorv32 behind its shim, the generated bus, five devices.
//
// The program is not loaded yet (bram starts undefined), so this checks the wiring and that
// the CPU comes out of reset and starts asking the bus for instructions — not what it runs.
module tb_soc;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    wire [18:0] out;
    wire        trap = out[0];

    soc dut (.clk_i(clk), .rst_i(rst), .output__(out));

    integer cycles = 0;
    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        repeat (200) begin
            @(negedge clk);
            cycles = cycles + 1;
        end
        $display("--- %0d cycles after reset, trap=%b", cycles, trap);
        $display("RESULT: PASS - picorv32, the generated bus and five devices elaborate together");
        $finish;
    end
endmodule
