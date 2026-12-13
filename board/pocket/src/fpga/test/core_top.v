module core_top (

//
// physical connections
//

///////////////////////////////////////////////////
// clock inputs 74.25mhz. not phase aligned, so treat these domains as asynchronous

input   wire            clk_74a, // mainclk1
input   wire            clk_74b, // mainclk1 

///////////////////////////////////////////////////
// cartridge interface
// switches between 3.3v and 5v mechanically
// output enable for multibit translators controlled by pic32

// GBA AD[15:8]
inout   wire    [7:0]   cart_tran_bank2,
output  wire            cart_tran_bank2_dir,

// GBA AD[7:0]
inout   wire    [7:0]   cart_tran_bank3,
output  wire            cart_tran_bank3_dir,

// GBA A[23:16]
inout   wire    [7:0]   cart_tran_bank1,
output  wire            cart_tran_bank1_dir,

// GBA [7] PHI#
// GBA [6] WR#
// GBA [5] RD#
// GBA [4] CS1#/CS#
//     [3:0] unwired
inout   wire    [7:4]   cart_tran_bank0,
output  wire            cart_tran_bank0_dir,

// GBA CS2#/RES#
inout   wire            cart_tran_pin30,
output  wire            cart_tran_pin30_dir,
// when GBC cart is inserted, this signal when low or weak will pull GBC /RES low with a special circuit
// the goal is that when unconfigured, the FPGA weak pullups won't interfere.
// thus, if GBC cart is inserted, FPGA must drive this high in order to let the level translators
// and general IO drive this pin.
output  wire            cart_pin30_pwroff_reset,

// GBA IRQ/DRQ
inout   wire            cart_tran_pin31,
output  wire            cart_tran_pin31_dir,

// infrared
input   wire            port_ir_rx,
output  wire            port_ir_tx,
output  wire            port_ir_rx_disable, 

// GBA link port
inout   wire            port_tran_si,
output  wire            port_tran_si_dir,
inout   wire            port_tran_so,
output  wire            port_tran_so_dir,
inout   wire            port_tran_sck,
output  wire            port_tran_sck_dir,
inout   wire            port_tran_sd,
output  wire            port_tran_sd_dir,
 
///////////////////////////////////////////////////
// cellular psram 0 and 1, two chips (64mbit x2 dual die per chip)

output  wire    [21:16] cram0_a,
inout   wire    [15:0]  cram0_dq,
input   wire            cram0_wait,
output  wire            cram0_clk,
output  wire            cram0_adv_n,
output  wire            cram0_cre,
output  wire            cram0_ce0_n,
output  wire            cram0_ce1_n,
output  wire            cram0_oe_n,
output  wire            cram0_we_n,
output  wire            cram0_ub_n,
output  wire            cram0_lb_n,

output  wire    [21:16] cram1_a,
inout   wire    [15:0]  cram1_dq,
input   wire            cram1_wait,
output  wire            cram1_clk,
output  wire            cram1_adv_n,
output  wire            cram1_cre,
output  wire            cram1_ce0_n,
output  wire            cram1_ce1_n,
output  wire            cram1_oe_n,
output  wire            cram1_we_n,
output  wire            cram1_ub_n,
output  wire            cram1_lb_n,

///////////////////////////////////////////////////
// sdram, 512mbit 16bit

output  wire    [12:0]  dram_a,
output  wire    [1:0]   dram_ba,
inout   wire    [15:0]  dram_dq,
output  wire    [1:0]   dram_dqm,
output  wire            dram_clk,
output  wire            dram_cke,
output  wire            dram_ras_n,
output  wire            dram_cas_n,
output  wire            dram_we_n,

///////////////////////////////////////////////////
// sram, 1mbit 16bit

output  wire    [16:0]  sram_a,
inout   wire    [15:0]  sram_dq,
output  wire            sram_oe_n,
output  wire            sram_we_n,
output  wire            sram_ub_n,
output  wire            sram_lb_n,

///////////////////////////////////////////////////
// vblank driven by dock for sync in a certain mode

input   wire            vblank,

///////////////////////////////////////////////////
// i/o to 6515D breakout usb uart

output  wire            dbg_tx,
input   wire            dbg_rx,

///////////////////////////////////////////////////
// i/o pads near jtag connector user can solder to

output  wire            user1,
input   wire            user2,

///////////////////////////////////////////////////
// RFU internal i2c bus 

inout   wire            aux_sda,
output  wire            aux_scl,

///////////////////////////////////////////////////
// RFU, do not use
output  wire            vpll_feed,


//
// logical connections
//

///////////////////////////////////////////////////
// video, audio output to scaler
output  wire    [23:0]  video_rgb,
output  wire            video_rgb_clock,
output  wire            video_rgb_clock_90,
output  wire            video_de,
output  wire            video_skip,
output  wire            video_vs,
output  wire            video_hs,
    
output  wire            audio_mclk,
input   wire            audio_adc,
output  wire            audio_dac,
output  wire            audio_lrck,

///////////////////////////////////////////////////
// bridge bus connection
// synchronous to clk_74a
output  wire            bridge_endian_little,
input   wire    [31:0]  bridge_addr,
input   wire            bridge_rd,
output  reg     [31:0]  bridge_rd_data,
input   wire            bridge_wr,
input   wire    [31:0]  bridge_wr_data,

///////////////////////////////////////////////////
// controller data
// 
// key bitmap:
//   [0]    dpad_up
//   [1]    dpad_down
//   [2]    dpad_left
//   [3]    dpad_right
//   [4]    face_a
//   [5]    face_b
//   [6]    face_x
//   [7]    face_y
//   [8]    trig_l1
//   [9]    trig_r1
//   [10]   trig_l2
//   [11]   trig_r2
//   [12]   trig_l3
//   [13]   trig_r3
//   [14]   face_select
//   [15]   face_start
//   [31:28] type
// joy values - unsigned
//   [ 7: 0] lstick_x
//   [15: 8] lstick_y
//   [23:16] rstick_x
//   [31:24] rstick_y
// trigger values - unsigned
//   [ 7: 0] ltrig
//   [15: 8] rtrig
//
input   wire    [31:0]  cont1_key,
input   wire    [31:0]  cont2_key,
input   wire    [31:0]  cont3_key,
input   wire    [31:0]  cont4_key,
input   wire    [31:0]  cont1_joy,
input   wire    [31:0]  cont2_joy,
input   wire    [31:0]  cont3_joy,
input   wire    [31:0]  cont4_joy,
input   wire    [15:0]  cont1_trig,
input   wire    [15:0]  cont2_trig,
input   wire    [15:0]  cont3_trig,
input   wire    [15:0]  cont4_trig
    
);

// ---------------------------------------------------------------------------
// A test core: the picture is the counters, and nothing else.
//
// Two colour ramps straight off the pixel counters, one blue bit that flips
// about once a second, and the timing the Spade generator uses — 12.288 MHz,
// 400 clocks a line, 512 lines a frame, 320x240 visible with a 10-pixel back
// porch. No machine, no SDRAM, no bridge.
//
// The point is the size. Forty-odd LEs means the bitstream for this design can
// be read, so an edit to it has a prediction attached before it is flashed,
// which is the thing the full core cannot offer.
//
//   make testcore      fit it (one Quartus run, on the host that has one)
//   board/mistral.sh decomp  board/test/output_files/test.rbf  test.bt
//   soc bitnet test.bt
// ---------------------------------------------------------------------------

    // the pixel clock: the PLL's 12.2880 MHz, and the 90-degree phase the
    // DDIO output to the scaler needs.
    wire clk_core_12288;
    wire clk_core_12288_90deg;
    wire pll_core_locked;

    mf_pllbase mp1 (
        .refclk   ( clk_74a ),
        .rst      ( 1'b0 ),
        .outclk_0 ( clk_core_12288 ),
        .outclk_1 ( clk_core_12288_90deg ),
        .locked   ( pll_core_locked )
    );

    // the APF holds the core until the PLL locks; there is no other reset here
    wire reset_n = pll_core_locked;

    assign video_rgb_clock    = clk_core_12288;
    assign video_rgb_clock_90 = clk_core_12288_90deg;

    // timing: 400 clocks a line, 512 lines a frame, 320x240 visible
    reg  [9:0] x;
    reg  [9:0] y;
    always @(posedge clk_core_12288) begin
        if (!reset_n) begin
            x <= 10'd0;
            y <= 10'd0;
        end else if (x == 10'd399) begin
            x <= 10'd0;
            y <= (y == 10'd511) ? 10'd0 : (y + 10'd1);
        end else begin
            x <= x + 10'd1;
        end
    end

    wire visible = (x >= 10'd10) && (x < 10'd330) && (y >= 10'd10) && (y < 10'd250);
    wire frame_start = (x == 10'd0) && (y == 10'd0);

    // one flip a second, so the picture proves the clock is running
    reg  [5:0] frames;
    always @(posedge clk_core_12288) begin
        if (!reset_n)              frames <= 6'd0;
        else if (frame_start)      frames <= frames + 6'd1;
    end
    wire blue = frames[5];

    // the picture: red ramps across the line, green down the frame, blue is that one bit
    reg  [23:0] rgb_out;
    reg         de_out;
    reg         vs_out;
    reg         hs_out;
    always @(posedge clk_core_12288) begin
        rgb_out <= visible ? { x[9:2], y[9:2], {8{blue}} } : 24'h000000;
        de_out  <= visible;
        vs_out  <= frame_start;
        hs_out  <= (x == 10'd3);
    end

    assign video_rgb  = rgb_out;
    assign video_de   = de_out;
    assign video_vs   = vs_out;
    assign video_hs   = hs_out;
    assign video_skip = 1'b0;

    // ---------------------------------------------------------------------
    // everything else the carrier asks for, held at a constant. A test core
    // should not need a story about the cartridge bus, the memories or the
    // debug UART, and holding them at an idle level is the whole of it.
    // ---------------------------------------------------------------------
    assign cart_tran_bank0_dir = 1'b0;
    assign cart_tran_bank1_dir = 1'b0;
    assign cart_tran_bank2_dir = 1'b0;
    assign cart_tran_bank3_dir = 1'b0;
    assign cart_tran_pin30_dir = 1'b0;
    assign cart_tran_pin31_dir = 1'b0;
    // the comment on this pin is emphatic: drive it high or the level
    // translators fight a GBC cartridge's /RES
    assign cart_pin30_pwroff_reset = 1'b1;

    assign port_ir_tx         = 1'b0;
    assign port_ir_rx_disable = 1'b0;
    assign port_tran_si_dir   = 1'b0;
    assign port_tran_so_dir   = 1'b0;
    assign port_tran_sck_dir  = 1'b0;
    assign port_tran_sd_dir   = 1'b0;

    // psram, sdram, sram: idle, deselected, outputs off
    assign cram0_a       = 6'd0;
    assign cram0_clk     = 1'b0;
    assign cram0_adv_n   = 1'b1;
    assign cram0_cre     = 1'b0;
    assign cram0_ce0_n   = 1'b1;
    assign cram0_ce1_n   = 1'b1;
    assign cram0_oe_n    = 1'b1;
    assign cram0_we_n    = 1'b1;
    assign cram0_ub_n    = 1'b1;
    assign cram0_lb_n    = 1'b1;

    assign cram1_a       = 6'd0;
    assign cram1_clk     = 1'b0;
    assign cram1_adv_n   = 1'b1;
    assign cram1_cre     = 1'b0;
    assign cram1_ce0_n   = 1'b1;
    assign cram1_ce1_n   = 1'b1;
    assign cram1_oe_n    = 1'b1;
    assign cram1_we_n    = 1'b1;
    assign cram1_ub_n    = 1'b1;
    assign cram1_lb_n    = 1'b1;

    assign dram_a     = 13'd0;
    assign dram_ba    = 2'd0;
    assign dram_dqm   = 2'b11;
    assign dram_clk   = 1'b0;
    assign dram_cke   = 1'b0;
    assign dram_ras_n = 1'b1;
    assign dram_cas_n = 1'b1;
    assign dram_we_n  = 1'b1;

    assign sram_a    = 17'd0;
    assign sram_oe_n = 1'b1;
    assign sram_we_n = 1'b1;
    assign sram_ub_n = 1'b1;
    assign sram_lb_n = 1'b1;

    assign dbg_tx     = 1'b1;
    assign user1      = 1'b0;
    assign aux_scl    = 1'b0;
    assign vpll_feed  = 1'b0;

    assign audio_mclk = 1'b0;
    assign audio_dac  = 1'b0;
    assign audio_lrck = 1'b0;

    // the bridge: little-endian and no data, so a host read sees zeroes rather
    // than a fabricated answer
    assign bridge_endian_little = 1'b1;
    always @(*) bridge_rd_data = 32'd0;   // the port is a `reg` in the carrier's list

endmodule
