// Replica of the timing block from open-fpga/core-template core_top.v
// (unmodified semantics) so we can diff the Spade port against it.
`timescale 1ns/1ps

module orig_video (
    input  wire        clk,
    input  wire        rst_n,
    output reg  [23:0] vidout_rgb,
    output reg         vidout_de,
    output reg         vidout_vs,
    output reg         vidout_hs
);
    localparam  VID_V_BPORCH = 'd10;
    localparam  VID_V_ACTIVE = 'd240;
    localparam  VID_V_TOTAL  = 'd512;
    localparam  VID_H_BPORCH = 'd10;
    localparam  VID_H_ACTIVE = 'd320;
    localparam  VID_H_TOTAL  = 'd400;

    reg [15:0]  frame_count;
    reg [9:0]   x_count;
    reg [9:0]   y_count;

    always @(posedge clk or negedge rst_n) begin
        if(~rst_n) begin
            x_count <= 0;
            y_count <= 0;
        end else begin
            vidout_de <= 0;
            vidout_vs <= 0;
            vidout_hs <= 0;

            x_count <= x_count + 1'b1;
            if(x_count == VID_H_TOTAL-1) begin
                x_count <= 0;
                y_count <= y_count + 1'b1;
                if(y_count == VID_V_TOTAL-1) begin
                    y_count <= 0;
                end
            end

            if(x_count == 0 && y_count == 0) begin
                vidout_vs <= 1;
                frame_count <= frame_count + 1'b1;
            end

            if(x_count == 3) begin
                vidout_hs <= 1;
            end

            vidout_rgb <= 24'h0;
            if(x_count >= VID_H_BPORCH && x_count < VID_H_ACTIVE+VID_H_BPORCH) begin
                if(y_count >= VID_V_BPORCH && y_count < VID_V_ACTIVE+VID_V_BPORCH) begin
                    vidout_de <= 1;
                    vidout_rgb[23:16] <= 8'd60;
                    vidout_rgb[15:8]  <= 8'd60;
                    vidout_rgb[7:0]   <= 8'd60;
                end
            end
        end
    end
endmodule
