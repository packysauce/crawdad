`timescale 1ns/1ps
// Cycle-accurate diff of the Spade video generator against the template's
// original Verilog timing block, plus checks of the colour pattern itself.
//
// Checks:
//   1. de / vs / hs identical to the original core_top.v timing, every cycle
//   2. every active line is exactly 320 px, frame is exactly 512*400 cycles
//   3. g == visible y, and r/b are a pure function of x,y plus one phase value
//      that advances by exactly 1 per frame (proves the frame counter flows)
module tb;
    reg clk = 0;
    reg rst = 1;      // Spade sync reset (active high)
    reg rst_n = 0;    // original async reset (active low)

    wire [26:0] o;
    wire [23:0] orgb;
    wire ode, ovs, ohs;

    video dut (.clk_i(clk), .rst_i(rst), .output__(o));
    orig_video golden (.clk(clk), .rst_n(rst_n), .vidout_rgb(orgb),
                       .vidout_de(ode), .vidout_vs(ovs), .vidout_hs(ohs));

    wire [7:0] r  = o[26:19];
    wire [7:0] g  = o[18:11];
    wire [7:0] b  = o[10:3];
    wire       de = o[2];
    wire       vs = o[1];
    wire       hs = o[0];

    integer errors = 0, checks = 0;
    integer mismatch_de = 0, mismatch_vs = 0, mismatch_hs = 0;
    integer de_in_line = 0, vis_x, vis_y, phase, phase_prev = -1;
    integer vs_pulses = 0, cycles_since_vs = 0, cyc = 0;
    integer frame_idx = -1, rgb_bad = 0, vis_line = 0;

    always #5 clk = ~clk;

    initial begin
        repeat (4) @(posedge clk);
        rst   <= 0;
        rst_n <= 1;
    end

    always @(posedge clk) begin
        if (rst || !rst_n) begin
            cyc <= 0;
            de_in_line = 0; cycles_since_vs = 0;
        end else begin
            cyc <= cyc + 1;
            cycles_since_vs = cycles_since_vs + 1;

            // 1. sync/de timing must match the original RTL cycle for cycle
            //    (cycle 0 differs only because sync vs async reset release)
            if (cyc > 1) begin
                checks = checks + 1;
                if (de !== ode) begin mismatch_de = mismatch_de + 1; errors = errors + 1; end
                if (vs !== ovs) begin mismatch_vs = mismatch_vs + 1; errors = errors + 1; end
                if (hs !== ohs) begin mismatch_hs = mismatch_hs + 1; errors = errors + 1; end
            end

            // 2 + 3. geometry and colour
            if (de) begin
                if (de_in_line == 0) begin
                    // first pixel of a line has visible x = 0, so r *is* the
                    // phase. It must be constant within a frame and advance by
                    // exactly 1 between frames.
                    if (vis_line == 0) begin
                        phase = r;
                        if (frame_idx >= 0 && phase != ((phase_prev + 1) & 8'hFF)) begin
                            $display("ERROR: phase %0d -> %0d at frame %0d", phase_prev, phase, frame_idx + 1);
                            errors = errors + 1;
                        end
                        phase_prev = phase;
                        frame_idx = frame_idx + 1;
                    end else if (r !== phase) begin
                        $display("ERROR: phase changed mid-frame at line %0d", vis_line);
                        errors = errors + 1;
                    end
                end
                de_in_line = de_in_line + 1;
                vis_x = de_in_line - 1;
                checks = checks + 1;
                if (de_in_line > 320) begin
                    $display("ERROR: line longer than 320 px at cyc %0d", cyc);
                    errors = errors + 1;
                end
                // the Spade pattern: r = vis_x + phase, g = vis_y, b = vis_x+vis_y+phase
                // vis_y == number of completed visible lines in this frame
                vis_y = vis_line;
                if (g !== (vis_y & 8'hFF)) begin rgb_bad = rgb_bad + 1; errors = errors + 1; end
                if (r !== ((vis_x + phase) & 8'hFF)) begin rgb_bad = rgb_bad + 1; errors = errors + 1; end
                if (b !== ((vis_x + vis_y + phase) & 8'hFF)) begin rgb_bad = rgb_bad + 1; errors = errors + 1; end
            end else if (de_in_line != 0) begin
                if (de_in_line != 320) begin
                    $display("ERROR: line had %0d visible pixels at cyc %0d", de_in_line, cyc);
                    errors = errors + 1;
                end
                de_in_line = 0;
                vis_line = vis_line + 1;
            end

            // frame timing: 400 * 512 = 204800 cycles
            if (vs) begin
                vs_pulses = vs_pulses + 1;
                if (vs_pulses > 1 && cycles_since_vs != 204800) begin
                    $display("ERROR: frame length %0d cycles, expected 204800", cycles_since_vs);
                    errors = errors + 1;
                end
                if (vis_line != 0 && vis_line != 240) begin
                    $display("ERROR: frame had %0d visible lines, expected 240", vis_line);
                    errors = errors + 1;
                end
                cycles_since_vs = 0;
                vis_line = 0;
            end

            if (vs_pulses == 4) begin
                $display("--- %0d cycles, %0d vs pulses, %0d checks", cyc, vs_pulses, checks);
                $display("de mismatches=%0d vs=%0d hs=%0d rgb errors=%0d",
                         mismatch_de, mismatch_vs, mismatch_hs, rgb_bad);
                if (errors == 0)
                    $display("RESULT: PASS - Spade video is cycle-identical to the template and the pattern is exact");
                else
                    $display("RESULT: FAIL - %0d errors", errors);
                $finish;
            end
        end
    end

    initial begin
        #20000000;
        $display("RESULT: FAIL - timeout, only %0d vs pulses", vs_pulses);
        $finish;
    end
endmodule
