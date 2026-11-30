`timescale 1ns/1ps
// Whole-core simulation: boots the APF framework + core_top + the Spade video and SDRAM
// blocks in iverilog, captures the video output to a PPM, and counts DRAM commands so you
// can tell whether the memory controller actually came up.
//
// This runs the same RTL that goes to Quartus, with behavioural stand-ins for the four
// megafunctions (sim/quartus_stubs.v). It is a logic simulator, not a Pocket: no framework
// host, no cartridge, no analog.
module tb_pocket;
    reg clk = 0;
    reg       bridge_spiss = 1'b1;
    reg       port_ir_rx = 1'b1;
    reg       vblank = 1'b0;

    always #6.734 clk = ~clk;      // 74.25 MHz

    // only the true inputs are driven; everything else is left open
    wire dbg_tx, user1, vpll_feed;
    wire bist, aux_sda, aux_scl;

    apf_top top (
        .clk_74a        (clk),
        .clk_74b        (clk),
        .bridge_spiss   (bridge_spiss),
        .port_ir_rx     (port_ir_rx),
        .vblank         (vblank),
        .dbg_tx         (dbg_tx),
        .dbg_rx         (1'b1),
        .user1          (user1),
        .user2          (1'b0),
        .bist           (bist),
        .vpll_feed      (vpll_feed),
        .aux_sda        (aux_sda),
        .aux_scl        (aux_scl)
    );

    // ---- video capture -------------------------------------------------
    integer frame [0:76799];       // 320 x 240
    integer px = 0, py = 0;
    integer frames = 0;
    integer fd, i;

    always @(posedge top.ic.video_rgb_clock) begin
        if (top.ic.video_vs) begin
            px <= 0;
            py <= 0;
        end else if (top.ic.video_de) begin
            frame[py * 320 + px] = top.ic.video_rgb;
            if (px == 319) begin
                px <= 0;
                py <= py + 1;
            end else begin
                px <= px + 1;
            end
        end
    end

    // ---- DRAM command counter ------------------------------------------
    integer mrs_count = 0, ref_count = 0, act_count = 0, nop_count = 0;

    always @(posedge clk) begin
        if (top.dram_cke) begin
            if (!top.dram_ras_n &&  top.dram_cas_n &&  top.dram_we_n) act_count = act_count + 1;
            if (!top.dram_ras_n && !top.dram_cas_n &&  top.dram_we_n) ref_count = ref_count + 1;
            if (!top.dram_ras_n && !top.dram_cas_n && !top.dram_we_n) mrs_count = mrs_count + 1;
            if ( top.dram_ras_n &&  top.dram_cas_n &&  top.dram_we_n) nop_count = nop_count + 1;
        end
    end

    // ---- frame dump ----------------------------------------------------
    task dump_ppm;
        input [255:0] name;
        begin
            fd = $fopen(name, "w");
            $fwrite(fd, "P3\n320 240\n255\n");
            for (i = 0; i < 76800; i = i + 1) begin
                $fwrite(fd, "%0d %0d %0d\n",
                        (frame[i] >> 16) & 255, (frame[i] >> 8) & 255, frame[i] & 255);
            end
            $fclose(fd);
        end
    endtask

    initial begin
        for (i = 0; i < 76800; i = i + 1) frame[i] = 0;

        // power-on, then let the PLL lock and the framework release reset
        repeat (20) @(posedge clk);
        bridge_spiss = 1'b1;

        wait (top.reset_n === 1'b1);
        $display("framework out of reset at %0t", $time);

        // The core's own reset_n is released by a host command over the bridge, and there is
        // no host here, so assert it directly. Everything downstream is the real logic.
        force top.ic.reset_n = 1'b1;
        $display("core reset released (forced: no host bridge in this testbench) at %0t", $time);

        // three VS pulses: first is partial, use the second as a full frame
        @(posedge top.ic.video_vs); frames = frames + 1;
        $display("first video_vs at %0t (frame %0d)", $time, frames);
        @(posedge top.ic.video_vs); frames = frames + 1;
        @(posedge top.ic.video_vs); frames = frames + 1;

        dump_ppm("frame.ppm");
        $display("--- video: %0d frames, %0d pixels captured", frames, py * 320 + px);
        $display("--- dram: %0d MRS, %0d refresh, %0d activate, %0d nop", mrs_count, ref_count, act_count, nop_count);

        if (ref_count > 0 && mrs_count > 0)
            $display("RESULT: PASS - video frames captured, SDRAM initialised and refreshing");
        else
            $display("RESULT: PARTIAL - video frames captured, but SDRAM saw no init/refresh");
        $finish;
    end

    initial begin
        #120000000;
        $display("RESULT: FAIL - timeout waiting for video (vs=%b, reset_n=%b)",
                 top.ic.video_vs, top.reset_n);
        $finish;
    end
endmodule
