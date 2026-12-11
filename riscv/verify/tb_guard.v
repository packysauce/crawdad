`timescale 1ns/1ps
`include "trace.vh"
// The guard seam against the matcher it was cut from: two implementations, one answer.
//
// `judge` takes a `Policy` and a `Request` as structs; `matcher` takes the same seven fields flat.
// They call the same functions today, so this is the harness that says the *packaging* did not
// change the behaviour -- and it is the one that will still be meaningful after the core stops
// calling `matcher` and starts calling the guard.
//
// The packed ports follow the rule the skill records: a Spade struct is one vector, fields most
// significant first.
//
//   Policy  {count, configs, addresses}   645 = 5 + 128 + 512
//   Request {address, size, access, machine}   38 = 32 + 3 + 2 + 1
//   Verdict {allow, code}                       4 = 1 + 3
module tb_guard;
    `include "trace.vh"

    reg [127:0] configs = 0;
    reg [511:0] addresses = 0;
    reg [4:0] count = 0;
    reg machine = 0;
    reg [1:0] access = 0;
    reg [31:0] address = 0;
    reg [2:0] size = 0;

    wire [2:0] from_matcher;
    wire [4:0] from_judge_full;

    matcher flat (
        .configs_i(configs),
        .addresses_i(addresses),
        .count_i(count),
        .machine_i(machine),
        .access_i(access),
        .address_i(address),
        .size_i(size),
        .output__(from_matcher)
    );

    // `guard` is the entity, not the function: it owns an engine, so the bench has to write the
    // policy and let the sixteen-cycle walk finish before a verdict means anything. That is the
    // point -- this is the seam as the bus will use it, engine included.
    reg clk = 0;
    reg rst = 1;
    reg policy_written = 0;
    always #5 clk = ~clk;

    guard seam (
        .clk_i(clk),
        .rst_i(rst),
        .policy_written_i(policy_written),
        .policy_i({count, configs, addresses}),
        .request_i({address, size, access, machine}),
        .output__(from_judge_full)
    );
    wire [3:0] from_judge = from_judge_full[4:1];   // {allow, code}; bit 0 is `busy`
    wire guard_busy = from_judge_full[0];

    integer disagreements = 0;
    integer checked = 0;
    integer trial;
    // one counter per loop: an earlier version reused a `reg [4:0]` for all of them, and a
    // five-bit counter cannot reach 40, so `for (index = 0; index < 40; ...)` never ended
    integer wait_cycles;
    integer privilege;
    integer kind;
    integer width;

    // A verdict is `{allow, code}`; the matcher answers `code` alone, so `allow` has to agree with
    // `code == 0` as well. Both are checked, because `allow` is the wire the bus will use.
    task automatic check(input [31:0] at);
        begin
            address = at;
            @(posedge clk);
            #1;
            checked = checked + 1;
            if (from_judge[2:0] !== from_matcher) begin
                disagreements = disagreements + 1;
                if (disagreements < 6) begin
                    $display("ERROR: %08x size %0d access %0d machine %0d: matcher %0d, judge %0d",
                             at, size, access, machine, from_matcher, from_judge[2:0]);
                end
            end else if (from_judge[3] !== (from_matcher == 0)) begin
                disagreements = disagreements + 1;
                $display("ERROR: allow disagrees with the code at %08x", at);
            end
        end
    endtask

    initial begin
        // a table with a locked NAPOT region, a TOR pair and an OFF hole -- the shapes the cases file
        // exercises, in one configuration
        configs = 128'h0000_0000_0000_0000_0000_0000_0000_0000;
        addresses = 512'h0;

        // entry 0: locked NAPOT, read-only, first 2 KB
        configs[7:0] = 8'h99;         // L=1, A=NAPOT, R
        addresses[31:0] = 32'h0000_007f;
        // entry 1: NAPOT read/write, second 2 KB
        configs[15:8] = 8'h1b;        // A=NAPOT, R+W
        addresses[63:32] = 32'h0000_00bf;
        // entry 2: TOR, read/write/execute, from the end of entry 1 up to 0x8000
        configs[23:16] = 8'h0d;       // A=TOR, X
        addresses[95:64] = 32'h0000_2000;
        // entry 3: OFF, deliberately
        configs[31:24] = 8'h00;
        count = 4;

        // release reset, then write the policy: the walk starts the cycle after `policy_written`
        repeat (2) @(posedge clk);
        rst <= 0;
        @(posedge clk);
        policy_written <= 1;
        @(posedge clk);
        policy_written <= 0;
        // sixteen entries, one a cycle, plus the cycle the walk arms on
        for (wait_cycles = 0; wait_cycles < 40; wait_cycles = wait_cycles + 1) @(posedge clk);
        if (guard_busy) begin
            $display("ERROR: the guard is still walking after 40 cycles");
            $finish;
        end

        size = 4;
        // every access kind, both privileges, across the whole map in 4-byte steps
        for (privilege = 0; privilege < 2; privilege = privilege + 1) begin
            machine = privilege[0];
            for (kind = 0; kind < 3; kind = kind + 1) begin
                access = kind[1:0];
                for (trial = 0; trial < 3000; trial = trial + 1) begin
                    check(trial * 4);
                end
            end
        end

        // and the boundaries that the regions actually have, at every width
        for (width = 1; width < 5; width = width + 1) begin
            size = width[2:0];
            for (trial = -4; trial < 8; trial = trial + 1) begin
                check(32'h0000_0800 + trial);
                check(32'h0000_1000 + trial);
            end
        end

        // sizes zero and the reserved encodings are declined by `check_regions`, so both must agree
        size = 0; check(32'h0000_0000);
        size = 3; check(32'h0000_0800);
        size = 5; check(32'h0000_0800);

        $display("--- %0d checks across the guard seam", checked);
        if (disagreements == 0)
            $display("RESULT: PASS - the guard seam and the matcher it was cut from agree on every access");
        else
            $display("RESULT: FAIL - %0d disagreements", disagreements);
        $finish;
    end
endmodule
