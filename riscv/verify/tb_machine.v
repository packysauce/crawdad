`timescale 1ns/1ps
// The generated bus decode, checked at every region boundary in riscv/machine.toml.
//
// Bit order follows the struct in machine.spade: the first field, bram, is the most
// significant bit and unmapped the least. Reordering the struct must fail here, because
// the bus wrapper in step 2 will rely on the packing.
module tb_machine;
    reg  [31:0] addr = 32'h0;
    wire [4:0]  sel;

    integer checks = 0;
    integer errors = 0;

    bus_decode dut (.addr_i(addr), .output__(sel));

    localparam [4:0] BRAM     = 5'b10000;
    localparam [4:0] CONSOLE  = 5'b01000;
    localparam [4:0] TIMER    = 5'b00100;
    localparam [4:0] SDRAM    = 5'b00010;
    localparam [4:0] UNMAPPED = 5'b00001;

    task check(input [31:0] a, input [4:0] want, input [8*32-1:0] what);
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
        // bram: 0x0000_0000 .. 0x0000_3fff
        check(32'h0000_0000, BRAM,     "bram base");
        check(32'h0000_0004, BRAM,     "bram word 1");
        check(32'h0000_3ffc, BRAM,     "bram last word");
        check(32'h0000_4000, UNMAPPED, "first byte past bram");

        // nothing between bram and the device pages
        check(32'h0000_8000, UNMAPPED, "gap above bram");
        check(32'h7fff_ffff, UNMAPPED, "top of the low half");

        // console: 0x8000_0000 .. 0x8000_0fff
        check(32'h8000_0000, CONSOLE,  "console base");
        check(32'h8000_0fff, CONSOLE,  "console top");
        check(32'h8000_1000, UNMAPPED, "past console");

        // timer: 0x8004_0000 .. 0x8004_0fff
        check(32'h8003_fffc, UNMAPPED, "below timer");
        check(32'h8004_0000, TIMER,    "mtime");
        check(32'h8004_0008, TIMER,    "mtimecmp");
        check(32'h8004_0fff, TIMER,    "timer top");
        check(32'h8004_1000, UNMAPPED, "past timer");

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
