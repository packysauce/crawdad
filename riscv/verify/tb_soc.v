`timescale 1ns/1ps
// The whole machine, running the first program.
//
// The generated include names the packed SocOut fields, including each option tag and payload.
`include "../bench/soc_io.vh"
`include "trace.vh"
module tb_soc;
    reg clk = 0;
    reg rst = 1;
    always #5 clk = ~clk;

    wire [SOC_BITS-1:0] out;
    wire                trap      = out[SOC_TRAP_MSB:SOC_TRAP_LSB];
    wire                halt_tag  = out[SOC_HALT_TAG_MSB:SOC_HALT_TAG_LSB];
    wire [7:0]          halt_code = out[SOC_HALT_CODE_MSB:SOC_HALT_CODE_LSB];
    wire                tx_tag    = out[SOC_TX_TAG_MSB:SOC_TX_TAG_LSB];
    wire [7:0]          tx        = out[SOC_TX_BYTE_MSB:SOC_TX_BYTE_LSB];

    pocket dut (.clk_i(clk), .rst_i(rst), .output__(out));

    reg [7:0] seen [0:15];
    integer seen_n = 0;
    reg [39:0] recent_bytes = 0;
    reg [8*64-1:0] line = 0;
    integer line_len = 0;
    integer foreground_lines = 0;
    integer bad_lines = 0;
    integer heartbeats = 0;
    integer halted = 0;
    reg [7:0] code = 0;

    always @(posedge clk) begin
        if (tx_tag) begin
            if (seen_n < 16) begin
                seen[seen_n] = tx;
                seen_n = seen_n + 1;
            end
            recent_bytes = {recent_bytes[31:0], tx};
            if (recent_bytes == {8'h74, 8'h69, 8'h63, 8'h6b, 8'h0a})
                heartbeats = heartbeats + 1;
            if (tx == 8'h0a) begin
                if (line == "tick") begin
                    if (foreground_lines != 7) bad_lines = bad_lines + 1;
                end else begin
                    case (foreground_lines)
                        0, 2, 3: if (line != "Hi") bad_lines = bad_lines + 1;
                        1, 4, 5: if (line != "beat") bad_lines = bad_lines + 1;
                        6: if (line != "ran 222751 edges, 8 polls") bad_lines = bad_lines + 1;
                        default: bad_lines = bad_lines + 1;
                    endcase
                    foreground_lines = foreground_lines + 1;
                end
                line = 0;
                line_len = 0;
            end else begin
                if (line_len >= 64) bad_lines = bad_lines + 1;
                line = (line << 8) | tx;
                line_len = line_len + 1;
            end
        end
        if (halt_tag && !halted) begin
            halted = 1;
            code = halt_code;
        end
    end

    integer cycles = 0;

    initial begin
        trace_begin("soc");
        repeat (3) @(negedge clk);
        rst = 0;
        // A watchdog, not a performance target: the kernel clears 4,800 bytes of text layer one
        // word at a time and waits for three 1 ms timer heartbeats. The budget covers both, while
        // still making a stuck access fail rather than hanging the gate.
        while (!halted && cycles < 400000) begin
            @(negedge clk);
            cycles = cycles + 1;
        end

        $display("--- %0d cycles, trap=%b, %0d bytes out, %0d heartbeats, halted=%0d code=%0d",
                 cycles, trap, seen_n, heartbeats, halted, code);

        trace_case("halted", 0, 0, halted, 1);
        trace_case("console H", 0, 0, seen_n > 0 ? seen[0] : 8'hff, 8'h48);
        trace_case("console i", 0, 0, seen_n > 1 ? seen[1] : 8'hff, 8'h69);
        trace_case("console nl", 0, 0, seen_n > 2 ? seen[2] : 8'hff, 8'h0a);
        trace_case("heartbeat", 0, 0, heartbeats >= 2, 1);
        trace_case("lines", 0, 0, foreground_lines, 7);
        trace_case("line errors", 0, 0, bad_lines, 0);
        trace_case("partial line", 0, 0, line_len, 0);
        trace_case("exit code", 0, 0, code, 0);
        trace_case("trap", 0, 0, trap, 0);
        trace_end("the machine traps, returns, and repeats its timer heartbeat");
        $finish;
    end
endmodule
