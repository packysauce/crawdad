`timescale 1ns/1ps
// The generated bus decode, checked at every region boundary in riscv/machine/src/spec.rs.
//
// Bit order follows the Decode struct: the first field, bram, is the most significant bit
// and unmapped the least. Adding a region shifts every constant here, which is the point —
// the bench cannot silently pass against a decode it no longer describes.
module tb_machine;
    reg  [31:0] addr = 32'h0;
    wire [8:0]  sel;

    integer checks = 0;
    integer errors = 0;

    bus_decode dut (.addr_i(addr), .output__(sel));

    localparam [8:0] BRAM     = 9'b10000_0000;
    localparam [8:0] SCREEN   = 9'b01000_0000;
    localparam [8:0] DATA     = 9'b00100_0000;
    localparam [8:0] CONSOLE  = 9'b00010_0000;
    localparam [8:0] TIMER    = 9'b00001_0000;
    localparam [8:0] EXIT     = 9'b00000_1000;
    localparam [8:0] MAILBOX  = 9'b00000_0100;
    localparam [8:0] SDRAM    = 9'b00000_0010;
    localparam [8:0] UNMAPPED = 9'b00000_0001;

    task automatic check(input [31:0] a, input [8:0] want, input [8*32-1:0] what);
        begin
            addr = a;
            #1;
            checks = checks + 1;
            if (sel !== want) begin
                errors = errors + 1;
                $display("FAIL %0s at %08x: sel=%b want=%b", what, a, sel, want);
            end
        end
    endtask

    initial begin
        // bram: 0x0000_0000 .. 0x0000_1fff, then the text layer
        check(32'h0000_0000, BRAM,     "bram base");
        check(32'h0000_0004, BRAM,     "bram word 1");
        check(32'h0000_1ffc, BRAM,     "bram last word");
        check(32'h0000_2000, SCREEN,   "first byte past bram");
        check(32'h0000_2004, SCREEN,   "text layer word 1");
        check(32'h0000_3ffc, SCREEN,   "text layer last word");
        check(32'h0000_4000, DATA,     "data base");
        check(32'h0000_5fff, DATA,     "data top");
        check(32'h0000_6000, UNMAPPED, "past data");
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

        if (errors == 0) begin
            $display("--- %0d decode checks, 0 failures", checks);
            $display("RESULT: PASS - bus decode matches the table at every boundary");
        end else begin
            $display("RESULT: FAIL - %0d of %0d decode checks failed", errors, checks);
        end
        $finish;
    end
endmodule
