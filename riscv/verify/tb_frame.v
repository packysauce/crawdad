`timescale 1ns/1ps
// Capture eight frames of the video entity so the picture can be looked at.
//
// The DUT's output is one packed 27-bit port: `VideoOut { r, g, b, de, vs, hs }` with fields most significant
// first, so r is [26:19], g [18:11], b [10:3], de [2], vs [1], hs [0].
module frame_tb;
    reg clk = 0;
    reg rst = 1;
    wire [26:0] out;

    video dut (.clk_i(clk), .rst_i(rst), .output__(out));

    wire [7:0] r  = out[26:19];
    wire [7:0] g  = out[18:11];
    wire [7:0] b  = out[10:3];
    wire       de = out[2];
    wire       vs = out[1];

    always #5 clk = ~clk;

    integer frame = 0;
    integer seen = 0;          // visible pixels so far in this frame
    integer fd;
    reg [7:0] rgb [0:320*240*3-1];
    integer i;

    initial begin
        repeat (4) @(posedge clk);
        rst <= 0;
    end

    always @(posedge clk) begin
        if (!rst) begin
            if (vs) begin
                if (seen > 0) begin
                    if (frame < 16) begin
                        fd = $fopen($sformatf("frame%0d.ppm", frame), "wb");
                        $fwrite(fd, "P6\n320 240\n255\n");
                        for (i = 0; i < 320 * 240 * 3; i = i + 1) begin
                            $fwrite(fd, "%c", rgb[i]);
                        end
                        $fclose(fd);
                        $display("wrote frame%0d.ppm (%0d visible pixels)", frame, seen);
                    end
                    frame = frame + 1;
                end
                seen = 0;
            end else if (de) begin
                if (frame == 0 && seen < 6) begin
                    $display("de pixel %0d: rgb %02x %02x %02x  raw %b", seen, r, g, b, out);
                end
                if (frame < 16) begin
                    rgb[seen * 3 + 0] = r;
                    rgb[seen * 3 + 1] = g;
                    rgb[seen * 3 + 2] = b;
                end
                seen = seen + 1;
            end
        end
        if (frame >= 16) begin
            $finish;
        end
    end
endmodule
