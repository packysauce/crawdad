`timescale 1ns/1ps
// The generated bus decode, checked at every machine region boundary.
module tb_machine;
    `include "trace.vh"
    `include "../build/generated/bench/region_decode.vh"
    reg  [31:0] addr = 32'h0;
    wire [DECODE_BITS-1:0] sel;

    bus_decode dut (.addr_i(addr), .output__(sel));

    localparam [DECODE_BITS-1:0] BRAM = DECODE_MEMORY0;
    localparam [DECODE_BITS-1:0] SCREEN = DECODE_FRAMEBUFFER0;
    localparam [DECODE_BITS-1:0] DATA = DECODE_DATARAM0;
    localparam [DECODE_BITS-1:0] CONSOLE = DECODE_CONSOLE0;
    localparam [DECODE_BITS-1:0] TIMER = DECODE_TIMER0;
    localparam [DECODE_BITS-1:0] EXIT = DECODE_EXIT0;
    localparam [DECODE_BITS-1:0] MAILBOX = DECODE_MAILBOX0;
    localparam [DECODE_BITS-1:0] SDRAM = DECODE_MEMORY1;
    localparam [DECODE_BITS-1:0] UNMAPPED = DECODE_UNMAPPED;

    task automatic check(input [31:0] a, input [DECODE_BITS-1:0] want, input [8*32-1:0] what);
        begin
            addr = a;
            #1;
            trace_case(what, a, 0, sel, want);
        end
    endtask

    initial begin
        trace_begin("bus_decode");
        // bram: 0x0000_0000 .. 0x0000_1fff, then the text layer
        check(REGION_MEMORY0_BASE, BRAM, "bram base");
        check(REGION_MEMORY0_BASE + 4, BRAM, "bram word 1");
        check(REGION_MEMORY0_BASE + REGION_MEMORY0_SIZE - 4, BRAM, "bram last word");
        check(REGION_FRAMEBUFFER0_BASE, SCREEN, "first byte past bram");
        check(REGION_FRAMEBUFFER0_BASE + 4, SCREEN, "text layer word 1");
        check(REGION_FRAMEBUFFER0_BASE + REGION_FRAMEBUFFER0_SIZE - 4, SCREEN, "text layer last word");
        check(REGION_DATARAM0_BASE, DATA, "data base");
        check(REGION_DATARAM0_BASE + REGION_DATARAM0_SIZE - 1, DATA, "data top");
        check(REGION_DATARAM0_BASE + REGION_DATARAM0_SIZE, UNMAPPED, "past data");
        check(32'h0000_8000, UNMAPPED, "gap above memory");
        check(32'h7fff_ffff, UNMAPPED, "top of the low half");

        // console: 0x8000_0000 .. 0x8000_0fff, then exit
        check(32'h8000_0000, CONSOLE,  "console base");
        check(32'h8000_0fff, CONSOLE,  "console top");
        check(32'h8000_1000, EXIT,     "exit base");
        check(32'h8000_1fff, EXIT,     "exit top");
        check(32'h8000_2000, UNMAPPED, "past exit");

        // timer: 0x8004_0000 .. 0x8004_0fff
        check(32'h8003_fffc, UNMAPPED, "below timer");
        check(32'h8004_0000, TIMER,    "mtime");
        check(32'h8004_0008, TIMER,    "mtimecmp");
        check(32'h8004_0fff, TIMER,    "timer top");
        check(32'h8004_1000, UNMAPPED, "past timer");

        // mailbox: 0x8008_0000 .. 0x8008_0fff
        check(32'h8007_fffc, UNMAPPED, "below mailbox");
        check(32'h8008_0000, MAILBOX,  "mailbox base");
        check(32'h8008_0fff, MAILBOX,  "mailbox top");
        check(32'h8008_1000, UNMAPPED, "past mailbox");

        // sdram: 0x9000_0000 .. 0x93ff_ffff
        check(32'h8fff_ffff, UNMAPPED, "below sdram");
        check(32'h9000_0000, SDRAM,    "sdram base");
        check(32'h93ff_fffc, SDRAM,    "sdram last word");
        check(32'h9400_0000, UNMAPPED, "past sdram");
        check(32'hffff_ffff, UNMAPPED, "top of the address space");

        trace_end("bus decode matches the table at every boundary");
        $finish;
    end
endmodule
