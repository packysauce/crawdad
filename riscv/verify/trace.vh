// The harness's side channel, shared by every bench.
//
// Include this inside a module body, then:
//
//     trace_begin("alu");
//     trace_case("sub", 7, 33, got, want);  // counts, records, only shouts on a mismatch
//     ...
//     trace_end("the Spade ALU agrees with isa::alu");
//
// What that buys, and why it is a file rather than a `$display` in each bench:
//
// - one shape for every failure, so `make verify` and a human read the same thing;
// - +VERBOSE prints every case, not just the failures;
// - +TRACEFILE=<path> appends `suite,case,what,a,b,got,want` per case, so a mismatch can be read by
//   `soc trace` instead of scraped from a terminal, and piped into whatever renderer comes
//   next. Numbers are plain hex, no padding, so the reader is not guessing at column widths.
//
// Deliberately dumb: no field slicing, no names. Offsets belong to the generated include for the
// bench's own port (`device_io.vh`, `exec_vectors.vh`), because a hand-sliced range is the bug
// this repo keeps re-learning.

`ifndef CRAWDAD_TRACE_VH
`define CRAWDAD_TRACE_VH

    reg  [8*16-1:0]  trace_suite;
    reg  [8*255-1:0] trace_path;
    integer          trace_file;
    reg              trace_verbose;
    integer          trace_cases;
    integer          trace_errors;

    task trace_begin(input [8*16-1:0] suite);
        begin
            trace_suite   = suite;
            trace_cases   = 0;
            trace_errors  = 0;
            trace_file    = 0;
            trace_verbose = $test$plusargs("VERBOSE");
            if ($value$plusargs("TRACEFILE=%s", trace_path)) begin
                trace_file = $fopen(trace_path, "a");
                if (trace_file == 0)
                    $display("trace: cannot open %0s, carrying on without it", trace_path);
            end
        end
    endtask

    // One check: what it was, the two operands that made the case, and both answers. Operands go
    // in as numbers rather than as a formatted string because a bench should not have to build
    // one, and a reader of the trace file should not have to parse one.
    task trace_case(
        input [8*12-1:0] what,
        input [31:0]     a,
        input [31:0]     b,
        input [31:0]     got,
        input [31:0]     want
    );
        begin
            trace_cases = trace_cases + 1;
            if (got !== want) begin
                trace_errors = trace_errors + 1;
                // The first few in full, then just the count: a systematic break must not bury
                // the one case that explains it.
                if (trace_errors <= 8)
                    $display("FAIL %0s %0s(%08x, %08x): got %08x, want %08x",
                             trace_suite, what, a, b, got, want);
            end else if (trace_verbose) begin
                $display("  %0s %0s(%08x, %08x) = %08x", trace_suite, what, a, b, got);
            end
            if (trace_file != 0)
                $fdisplay(trace_file, "%0s,%0d,%0s,%08x,%08x,%08x,%08x",
                          trace_suite, trace_cases, what, a, b, got, want);
        end
    endtask

    task trace_end(input [8*64-1:0] claim);
        begin
            if (trace_file != 0) begin
                $fflush(trace_file);
                $fclose(trace_file);
                trace_file = 0;
                $display("--- trace written to %0s", trace_path);
            end
            if (trace_errors == 0) begin
                $display("--- %0d cases in %0s", trace_cases, trace_suite);
                $display("RESULT: PASS - %0s", claim);
            end else begin
                $display("RESULT: FAIL - %0d of %0d cases in %0s disagreed",
                         trace_errors, trace_cases, trace_suite);
                // A bench that only prints FAIL is a bench `make verify` cannot see: vvp exits
                // zero and every script around it carries on. `$fatal` is the exit code.
                $fatal(1, "trace errors");
            end
        end
    endtask

`endif
