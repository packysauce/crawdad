`timescale 1ns/1ps
// The whole machine, running the first program.
//
// SocOut is packed most significant first: tx (tag + byte), halt (tag + code), trap. That
// ordering cost a debugging session once — the bench read the payload bits as tags and saw
// nothing — so the field offsets are named here once.
module tb_soc;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    wire [18:0] out;
    wire        trap       = out[0];
    wire        halt_tag   = out[9];
    wire [7:0]  halt_code  = out[8:1];
    wire        tx_tag     = out[18];
    wire [7:0]  tx         = out[17:10];

    pocket dut (.clk_i(clk), .rst_i(rst), .output__(out));

    reg [7:0] seen [0:15];
    integer seen_n = 0;
    integer halted = 0;
    reg [7:0] code = 0;

    always @(posedge clk) begin
        if (tx_tag && seen_n < 16) begin
            seen[seen_n] = tx;
            seen_n = seen_n + 1;
        end
        if (halt_tag && !halted) begin
            halted = 1;
            code = halt_code;
        end
    end

    integer cycles = 0;
    integer errors = 0;

    task automatic want(input [8*8-1:0] what, input [7:0] got, input [7:0] expecting);
        begin
            if (got !== expecting) begin
                errors = errors + 1;
                $display("FAIL %0s: got %02x want %02x", what, got, expecting);
            end
        end
    endtask

    initial begin
        repeat (3) @(negedge clk);
        rst = 0;
        // A watchdog, not a performance target: the kernel clears 4,800 bytes of text layer one
        // word at a time, which is ~1,200 bus transactions before it prints anything. Big enough
        // for that, small enough that a program stuck on an unacknowledged access fails here
        // rather than hanging the gate.
        while (!halted && cycles < 100000) begin
            @(negedge clk);
            cycles = cycles + 1;
        end

        $display("--- %0d cycles, trap=%b, %0d bytes out, halted=%0d code=%0d",
                 cycles, trap, seen_n, halted, code);

        if (!halted) begin
            errors = errors + 1;
            $display("FAIL the program never halted");
        end
        want("byte 0", seen_n > 0 ? seen[0] : 8'hff, 8'h48);
        want("byte 1", seen_n > 1 ? seen[1] : 8'hff, 8'h69);
        want("byte 2", seen_n > 2 ? seen[2] : 8'hff, 8'h0a);
        want("exit code", code, 8'h00);
        want("trap", {7'd0, trap}, 8'h00);

        if (errors == 0) begin
            $display("RESULT: PASS - the machine ran its first program");
        end else begin
            $display("RESULT: FAIL - %0d checks", errors);
        end
        $finish;
    end
endmodule
