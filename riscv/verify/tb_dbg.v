`timescale 1ns/1ps
// Watch the first fetches. SocOut is packed MSB first:
//   tx 9 | halt 9 | trap 1 | dbg_valid 1 | dbg_ready 1 | dbg_addr 32 | dbg_rdata 32   = 85
module tb_dbg;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    wire [84:0] out;
    wire        trap      = out[66];
    wire        dbg_valid = out[65];
    wire        dbg_ready = out[64];
    wire [31:0] dbg_addr  = out[63:32];
    wire [31:0] dbg_rdata = out[31:0];

    pocket dut (.clk_i(clk), .rst_i(rst), .keys_i(16'd0), .output__(out));

    integer i;
    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        for (i = 0; i < 20; i = i + 1) begin
            @(negedge clk);
            $display("t%0d valid=%b ready=%b addr=%08x rdata=%08x trap=%b",
                     i, dbg_valid, dbg_ready, dbg_addr, dbg_rdata, trap);
        end
        $finish;
    end
endmodule
