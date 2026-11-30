`timescale 1ns/1ps
// Simulation-only stand-ins for the Quartus megafunction primitives the APF framework and
// template IP instantiate. Behaviourally close enough to run the framework in iverilog.
// These are NOT vendor models and say nothing about timing; synthesis still uses Quartus IP.
//
// Every parameter the generated wrappers override is declared and ignored, because iverilog
// treats an override of an undeclared parameter as an error.
//
// To use Intel's models instead: point iverilog at $QUARTUS_ROOTDIR/eda/sim_lib/altera_mf.v
// and cyclonev_atoms.v.

// ---------------------------------------------------------------- PLL
// 74.25 MHz reference -> 12.288 MHz pixel clock, divided by 6 here (12.375 MHz: close enough
// for logic simulation) plus a ~20 ns shifted copy standing in for the 90 degree clock.
module altera_pll #(
    parameter fractional_vco_multiplier = 0,
    parameter reference_clock_frequency = 0,
    parameter operation_mode = 0,
    parameter number_of_clocks = 0,
    parameter output_clock_frequency0 = 0,
    parameter phase_shift0 = 0,
    parameter duty_cycle0 = 0,
    parameter output_clock_frequency1 = 0,
    parameter phase_shift1 = 0,
    parameter duty_cycle1 = 0,
    parameter output_clock_frequency2 = 0,
    parameter phase_shift2 = 0,
    parameter duty_cycle2 = 0,
    parameter output_clock_frequency3 = 0,
    parameter phase_shift3 = 0,
    parameter duty_cycle3 = 0,
    parameter output_clock_frequency4 = 0,
    parameter phase_shift4 = 0,
    parameter duty_cycle4 = 0,
    parameter output_clock_frequency5 = 0,
    parameter phase_shift5 = 0,
    parameter duty_cycle5 = 0,
    parameter output_clock_frequency6 = 0,
    parameter phase_shift6 = 0,
    parameter duty_cycle6 = 0,
    parameter output_clock_frequency7 = 0,
    parameter phase_shift7 = 0,
    parameter duty_cycle7 = 0,
    parameter output_clock_frequency8 = 0,
    parameter phase_shift8 = 0,
    parameter duty_cycle8 = 0,
    parameter output_clock_frequency9 = 0,
    parameter phase_shift9 = 0,
    parameter duty_cycle9 = 0,
    parameter output_clock_frequency10 = 0,
    parameter phase_shift10 = 0,
    parameter duty_cycle10 = 0,
    parameter output_clock_frequency11 = 0,
    parameter phase_shift11 = 0,
    parameter duty_cycle11 = 0,
    parameter output_clock_frequency12 = 0,
    parameter phase_shift12 = 0,
    parameter duty_cycle12 = 0,
    parameter output_clock_frequency13 = 0,
    parameter phase_shift13 = 0,
    parameter duty_cycle13 = 0,
    parameter output_clock_frequency14 = 0,
    parameter phase_shift14 = 0,
    parameter duty_cycle14 = 0,
    parameter output_clock_frequency15 = 0,
    parameter phase_shift15 = 0,
    parameter duty_cycle15 = 0,
    parameter output_clock_frequency16 = 0,
    parameter phase_shift16 = 0,
    parameter duty_cycle16 = 0,
    parameter output_clock_frequency17 = 0,
    parameter phase_shift17 = 0,
    parameter duty_cycle17 = 0,
    parameter pll_type = 0,
    parameter pll_subtype = 0
) (
    input  wire refclk,
    input  wire rst,
    output wire outclk_0,
    output wire outclk_1,
    output wire outclk_2,
    output wire outclk_3,
    output wire outclk_4,
    output wire [4:0] outclk,
    output wire fboutclk,
    input  wire fbclk,
    output wire locked
);
    reg [2:0] div = 3'd0;
    reg       clk0 = 1'b0;

    always @(posedge refclk) begin
        if (div == 3'd2) begin
            div  <= 3'd0;
            clk0 <= ~clk0;
        end else begin
            div <= div + 3'd1;
        end
    end

    assign outclk_0 = clk0;
    assign #20 outclk_1 = clk0;
    assign outclk_2 = 1'b0;
    assign outclk_3 = 1'b0;
    assign outclk_4 = 1'b0;
    assign outclk   = {outclk_4, outclk_3, outclk_2, outclk_1, outclk_0};
    assign fboutclk = 1'b0;
    assign locked   = ~rst;
endmodule

// ------------------------------------------------------- dual-port RAM
// 256 x 32, read-during-write returns new data, one output register per port.
module altsyncram #(
    parameter address_reg_b = 0,
    parameter clock_enable_input_a = 0,
    parameter clock_enable_input_b = 0,
    parameter clock_enable_output_a = 0,
    parameter clock_enable_output_b = 0,
    parameter indata_reg_b = 0,
    parameter init_file = 0,
    parameter intended_device_family = 0,
    parameter lpm_type = 0,
    parameter numwords_a = 0,
    parameter numwords_b = 0,
    parameter operation_mode = 0,
    parameter outdata_aclr_a = 0,
    parameter outdata_aclr_b = 0,
    parameter outdata_reg_a = 0,
    parameter outdata_reg_b = 0,
    parameter power_up_uninitialized = 0,
    parameter read_during_write_mode_port_a = 0,
    parameter read_during_write_mode_port_b = 0,
    parameter widthad_a = 0,
    parameter widthad_b = 0,
    parameter width_a = 0,
    parameter width_b = 0,
    parameter width_byteena_a = 0,
    parameter width_byteena_b = 0,
    parameter wrcontrol_wraddress_reg_b = 0
) (
    address_a, address_b, clock0, clock1, data_a, data_b, wren_a, wren_b,
    q_a, q_b, aclr0, aclr1, addressstall_a, addressstall_b,
    byteena_a, byteena_b, clocken0, clocken1, clocken2, clocken3,
    eccstatus, rden_a, rden_b
);
    input  wire [7:0]  address_a, address_b;
    input  wire        clock0, clock1;
    input  wire [31:0] data_a, data_b;
    input  wire        wren_a, wren_b;
    output wire [31:0] q_a, q_b;
    input  wire        aclr0, aclr1, addressstall_a, addressstall_b;
    input  wire [0:0]  byteena_a, byteena_b;
    input  wire        clocken0, clocken1, clocken2, clocken3;
    output wire [1:0]  eccstatus;
    input  wire        rden_a, rden_b;

    reg [31:0] mem [0:255];
    reg [31:0] qa_r = 32'h0;
    reg [31:0] qb_r = 32'h0;
    integer i;

    initial for (i = 0; i < 256; i = i + 1) mem[i] = 32'h0;

    always @(posedge clock0) begin
        if (wren_a) mem[address_a] <= data_a;
        qa_r <= wren_a ? data_a : mem[address_a];
    end

    always @(posedge clock1) begin
        if (wren_b) mem[address_b] <= data_b;
        qb_r <= wren_b ? data_b : mem[address_b];
    end

    assign q_a = qa_r;
    assign q_b = qb_r;
    assign eccstatus = 2'b00;
endmodule

// --------------------------------------------------------- bidirectional DDIO
module altddio_bidir #(
    parameter extend_oe_disable = 0,
    parameter implement_input_in_lcell = 0,
    parameter intended_device_family = 0,
    parameter invert_output = 0,
    parameter lpm_hint = 0,
    parameter lpm_type = 0,
    parameter oe_reg = 0,
    parameter power_up_high = 0,
    parameter width = 0
) (
    datain_h, datain_l, inclock, oe, outclock, padio, dataout_h, dataout_l,
    aclr, aset, combout, dqsundelayedout, inclocken, oe_out, outclocken, sclr, sset
);
    input  wire [11:0] datain_h, datain_l;
    input  wire        inclock, oe, outclock;
    inout  wire [11:0] padio;
    output wire [11:0] dataout_h, dataout_l;
    input  wire        aclr, aset, inclocken, outclocken, sclr, sset;
    output wire [11:0] combout, dqsundelayedout;
    output wire        oe_out;

    reg [11:0] out_r;
    always @(posedge outclock) out_r <= datain_h;

    assign padio = oe ? out_r : 12'hzzz;
    assign dataout_h = padio;
    assign dataout_l = padio;
    assign combout = padio;
    assign dqsundelayedout = padio;
    assign oe_out = oe;
endmodule

// ------------------------------------------------------------ DDIO output
module altddio_out #(
    parameter extend_oe_disable = 0,
    parameter intended_device_family = 0,
    parameter invert_output = 0,
    parameter lpm_hint = 0,
    parameter lpm_type = 0,
    parameter oe_reg = 0,
    parameter power_up_high = 0,
    parameter width = 0
) (
    datain_h, datain_l, outclock, dataout, aclr, aset, oe, oe_out, outclocken, sclr, sset
);
    input  wire [0:0] datain_h, datain_l;
    input  wire       outclock;
    output wire [0:0] dataout;
    input  wire       aclr, aset, oe, outclocken, sclr, sset;
    output wire       oe_out;

    assign dataout = datain_h;
    assign oe_out = oe;
endmodule
