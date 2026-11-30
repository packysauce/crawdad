`ifdef COCOTB_SIM
    `define COCOTB_CODE(name) \
        string __top_module; \
        string __vcd_file; \
        initial begin \
            if ($value$plusargs("TOP_MODULE=%s", __top_module) && __top_module == `"name`" && $value$plusargs("VCD_FILENAME=%s", __vcd_file)) begin \
                $dumpfile (__vcd_file); \
                $dumpvars (0, sp_name ); \
            end \
        end
`else
    `define COCOTB_CODE(name)
`endif


module sp_std_cdc_sync2_1637  (
        input clk_i,
        input input_i,
        output output__
    );
    `COCOTB_CODE( std::cdc::sync2[1637] )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_input ;
    assign sp_input  = input_i;
    (* src = "<compiler dir>/stdlib/cdc.spade:14,14" *)
    reg sp_sync1 ;
    (* src = "<compiler dir>/stdlib/cdc.spade:15,14" *)
    reg sp_sync2 ;
    always @(posedge sp_clk ) begin
        sp_sync1  <= sp_input ;
    end
    always @(posedge sp_clk ) begin
        sp_sync2  <= sp_sync1 ;
    end
    assign output__ = sp_sync2 ;
endmodule


module sp_std_cdc_sync2_bool  (
        input clk_i,
        input input_i,
        output output__
    );
    `COCOTB_CODE( std::cdc::sync2_bool )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_input ;
    assign sp_input  = input_i;
    (* src = "<compiler dir>/stdlib/cdc.spade:31,14" *)
    logic _e_542;
    (* src = "<compiler dir>/stdlib/cdc.spade:31,14" *)
    
    sp_std_cdc_sync2_1637  sp_sync2_0 (.clk_i(sp_clk ), .input_i(sp_input ), .output__(_e_542));
    assign output__ = _e_542;
endmodule


module sp_std_conv_tri_to_bool  (
        input t_i,
        output output__
    );
    `COCOTB_CODE( std::conv::tri_to_bool )
    logic sp_t ;
    assign sp_t  = t_i;
    (* src = "<compiler dir>/stdlib/conv.spade:80,5" *)
    logic _e_826;
    (* src = "<compiler dir>/stdlib/conv.spade:80,5" *)
    
    sp_std_conv_impl_12_as_bool  sp_as_bool_0 (.self_i(sp_t ), .output__(_e_826));
    assign output__ = _e_826;
endmodule


module sp_std_io_rising_edge  (
        input clk_i,
        input value_i,
        output output__
    );
    `COCOTB_CODE( std::io::rising_edge )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_value ;
    assign sp_value  = value_i;
    (* src = "<compiler dir>/stdlib/io.spade:12,14" *)
    reg sp_old_value ;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3165;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3164;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_1068;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3173;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3174;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3172;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1066;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_3165 = {sp_old_value };
    assign _e_3164 = ~_e_3165;
    assign _e_1068 = _e_3164;
    assign _e_3173 = {sp_value };
    assign _e_3174 = {_e_1068};
    assign _e_3172 = _e_3173 & _e_3174;
    assign _e_1066 = _e_3172;
    assign output__ = _e_1066;
endmodule


module sp_std_io_falling_edge  (
        input clk_i,
        input value_i,
        output output__
    );
    `COCOTB_CODE( std::io::falling_edge )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_value ;
    assign sp_value  = value_i;
    (* src = "<compiler dir>/stdlib/io.spade:27,14" *)
    reg sp_old_value ;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3183;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3182;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3181;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3191;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3192;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3190;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3189;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_3183 = {sp_value };
    assign _e_3182 = ~_e_3183;
    assign _e_3181 = _e_3182;
    assign _e_3191 = {_e_3181};
    assign _e_3192 = {sp_old_value };
    assign _e_3190 = _e_3191 & _e_3192;
    assign _e_3189 = _e_3190;
    assign output__ = _e_3189;
endmodule


module bus_decode (
        input[31:0] addr_i,
        output[4:0] output__
    );
    `COCOTB_CODE( bus_decode )
    logic[31:0] sp_addr ;
    assign sp_addr  = addr_i;
    localparam[31:0] _e_1756 = 32'd16384;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic sp_bram ;
    localparam[31:0] _e_1761 = 32'd2147483648;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_1759;
    localparam[31:0] _e_1764 = 32'd2147487744;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_1762;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3207;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3208;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3206;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_console ;
    localparam[31:0] _e_1769 = 32'd2147745792;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3215;
    localparam[31:0] _e_1772 = 32'd2147749888;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_1770;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3221;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3222;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3220;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_timer ;
    localparam[31:0] _e_1777 = 32'd2415919104;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3229;
    localparam[31:0] _e_1780 = 32'd2483027968;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_1778;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3235;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3236;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3234;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_sdram ;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3245;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3246;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3244;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_1784;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3255;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3256;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3254;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_1783;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3265;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3266;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3264;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic sp_mapped ;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3275;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3274;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_1795;
    (* src = "src/machine.spade:23,5" *)
    logic[4:0] _e_1790;
    assign sp_bram  = sp_addr  < _e_1756;
    assign _e_1759 = sp_addr  >= _e_1761;
    assign _e_1762 = sp_addr  < _e_1764;
    assign _e_3207 = {_e_1759};
    assign _e_3208 = {_e_1762};
    assign _e_3206 = _e_3207 & _e_3208;
    assign sp_console  = _e_3206;
    assign _e_3215 = sp_addr  >= _e_1769;
    assign _e_1770 = sp_addr  < _e_1772;
    assign _e_3221 = {_e_3215};
    assign _e_3222 = {_e_1770};
    assign _e_3220 = _e_3221 & _e_3222;
    assign sp_timer  = _e_3220;
    assign _e_3229 = sp_addr  >= _e_1777;
    assign _e_1778 = sp_addr  < _e_1780;
    assign _e_3235 = {_e_3229};
    assign _e_3236 = {_e_1778};
    assign _e_3234 = _e_3235 & _e_3236;
    assign sp_sdram  = _e_3234;
    assign _e_3245 = {sp_bram };
    assign _e_3246 = {sp_console };
    assign _e_3244 = _e_3245 | _e_3246;
    assign _e_1784 = _e_3244;
    assign _e_3255 = {_e_1784};
    assign _e_3256 = {sp_timer };
    assign _e_3254 = _e_3255 | _e_3256;
    assign _e_1783 = _e_3254;
    assign _e_3265 = {_e_1783};
    assign _e_3266 = {sp_sdram };
    assign _e_3264 = _e_3265 | _e_3266;
    assign sp_mapped  = _e_3264;
    assign _e_3275 = {sp_mapped };
    assign _e_3274 = ~_e_3275;
    assign _e_1795 = _e_3274;
    assign _e_1790 = {sp_bram , sp_console , sp_timer , sp_sdram , _e_1795};
    assign output__ = _e_1790;
endmodule


module sp_pocket_spade_machine_region_bases  (
        output[127:0] output__
    );
    `COCOTB_CODE( pocket_spade::machine::region_bases )
    localparam[31:0] _e_1799 = 32'd0;
    localparam[31:0] _e_1800 = 32'd2147483648;
    localparam[31:0] _e_1801 = 32'd2147745792;
    localparam[31:0] _e_1802 = 32'd2415919104;
    (* src = "src/machine.spade:42,5" *)
    logic[127:0] _e_1798;
    assign _e_1798 = {_e_1799, _e_1800, _e_1801, _e_1802};
    assign output__ = _e_1798;
endmodule


module sp_pocket_spade_sdram_delay_of  (
        input[2:0] op_i,
        output[15:0] output__
    );
    `COCOTB_CODE( pocket_spade::sdram::delay_of )
    logic[2:0] sp_op ;
    assign sp_op  = op_i;
    logic _e_2831;
    localparam[15:0] _e_1807 = 2;
    logic _e_2833;
    localparam[15:0] _e_1809 = 2;
    logic _e_2835;
    localparam[15:0] _e_1811 = 2;
    logic _e_2837;
    localparam[15:0] _e_1813 = 2;
    logic _e_2839;
    localparam[15:0] _e_1815 = 8;
    logic _e_2841;
    localparam[15:0] _e_1817 = 2;
    logic _e_2843;
    localparam[15:0] _e_1819 = 1;
    (* src = "src/sdram.spade:63,5" *)
    logic[15:0] _e_1804;
    assign _e_2831 = sp_op [2:0] == 3'd1;
    assign _e_2833 = sp_op [2:0] == 3'd2;
    assign _e_2835 = sp_op [2:0] == 3'd3;
    assign _e_2837 = sp_op [2:0] == 3'd4;
    assign _e_2839 = sp_op [2:0] == 3'd5;
    assign _e_2841 = sp_op [2:0] == 3'd6;
    assign _e_2843 = sp_op [2:0] == 3'd0;
    always_comb begin
        priority casez ({_e_2831, _e_2833, _e_2835, _e_2837, _e_2839, _e_2841, _e_2843})
            7'b1??????: _e_1804 = _e_1807;
            7'b01?????: _e_1804 = _e_1809;
            7'b001????: _e_1804 = _e_1811;
            7'b0001???: _e_1804 = _e_1813;
            7'b00001??: _e_1804 = _e_1815;
            7'b000001?: _e_1804 = _e_1817;
            7'b0000001: _e_1804 = _e_1819;
            7'b?: _e_1804 = 16'dx;
        endcase
    end
    assign output__ = _e_1804;
endmodule


module sp_pocket_spade_sdram_step  (
        input[56:0] c_i,
        input[1:0] bank_i,
        input[12:0] row_i,
        input req_valid_i,
        input req_write_i,
        output[56:0] output__
    );
    `COCOTB_CODE( pocket_spade::sdram::step )
    logic[56:0] sp_c ;
    assign sp_c  = c_i;
    logic[1:0] sp_bank ;
    assign sp_bank  = bank_i;
    logic[12:0] sp_row ;
    assign sp_row  = row_i;
    logic sp_req_valid ;
    assign sp_req_valid  = req_valid_i;
    logic sp_req_write ;
    assign sp_req_write  = req_write_i;
    (* src = "src/sdram.spade:77,29" *)
    logic[15:0] _e_1822;
    localparam[15:0] _e_1824 = 500;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic sp_refresh_due ;
    (* src = "src/sdram.spade:78,25" *)
    logic _e_1828;
    (* src = "src/sdram.spade:78,42" *)
    logic[1:0] _e_1831;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1830;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3287;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3288;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3286;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3285;
    (* src = "src/sdram.spade:78,67" *)
    logic[12:0] _e_1835;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3295;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3299;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3300;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3298;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_row_hit ;
    (* src = "src/sdram.spade:80,25" *)
    logic[2:0] _e_1841;
    localparam[2:0] _e_1843 = 0;
    (* src = "<compiler dir>/core/ops.spade:58,9" *)
    logic _e_1840;
    (* src = "src/sdram.spade:81,12" *)
    logic[2:0] _e_1847;
    localparam[2:0] _e_1849 = 4;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3309;
    (* src = "src/sdram.spade:81,31" *)
    logic[2:0] _e_1851;
    (* src = "src/sdram.spade:81,49" *)
    logic[2:0] _e_1854;
    localparam[2:0] _e_1856 = 1;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1853;
    (* src = "src/sdram.spade:81,68" *)
    logic[2:0] _e_1858;
    (* src = "src/sdram.spade:81,86" *)
    logic[2:0] _e_1860;
    (* src = "src/sdram.spade:81,46" *)
    logic[2:0] _e_1852;
    (* src = "src/sdram.spade:81,9" *)
    logic[2:0] _e_1845;
    (* src = "src/sdram.spade:83,12" *)
    logic _e_1865;
    (* src = "src/sdram.spade:83,27" *)
    logic[2:0] _e_1868;
    (* src = "src/sdram.spade:83,44" *)
    logic[2:0] _e_1870;
    (* src = "src/sdram.spade:83,9" *)
    logic[2:0] _e_1864;
    (* src = "src/sdram.spade:86,28" *)
    logic[2:0] _e_1880;
    (* src = "src/sdram.spade:86,44" *)
    logic[2:0] _e_1882;
    (* src = "src/sdram.spade:86,13" *)
    logic[2:0] _e_1877;
    (* src = "src/sdram.spade:87,19" *)
    logic _e_1884;
    (* src = "src/sdram.spade:88,13" *)
    logic[2:0] _e_1887;
    (* src = "src/sdram.spade:90,13" *)
    logic[2:0] _e_1889;
    (* src = "src/sdram.spade:87,16" *)
    logic[2:0] _e_1883;
    (* src = "src/sdram.spade:85,9" *)
    logic[2:0] _e_1874;
    (* src = "src/sdram.spade:93,9" *)
    logic[2:0] _e_1891;
    (* src = "src/sdram.spade:84,12" *)
    logic[2:0] _e_1871;
    (* src = "src/sdram.spade:82,12" *)
    logic[2:0] _e_1861;
    (* src = "src/sdram.spade:80,22" *)
    logic[2:0] sp_chosen ;
    (* src = "src/sdram.spade:96,24" *)
    logic[2:0] sp_anon ;
    logic _e_2885;
    localparam[0:0] _e_2886 = 1;
    (* src = "src/sdram.spade:98,14" *)
    logic[2:0] _e_1899;
    (* src = "src/sdram.spade:96,18" *)
    logic[2:0] sp_op ;
    (* src = "src/sdram.spade:101,31" *)
    logic[2:0] _e_1904;
    (* src = "src/sdram.spade:101,40" *)
    logic[15:0] _e_1906;
    (* src = "src/sdram.spade:101,49" *)
    logic[2:0] _e_1908;
    (* src = "src/sdram.spade:101,30" *)
    logic[21:0] _e_1938;
    (* src = "src/sdram.spade:102,9" *)
    logic[2:0] _e_1910;
    (* src = "src/sdram.spade:102,9" *)
    logic[15:0] _e_1911;
    (* src = "src/sdram.spade:102,9" *)
    logic[2:0] __n1;
    logic _e_2889;
    localparam[15:0] _e_2891 = 0;
    logic _e_2890;
    localparam[0:0] _e_2892 = 1;
    logic _e_2893;
    logic _e_2894;
    (* src = "src/sdram.spade:102,32" *)
    logic[2:0] _e_1914;
    (* src = "src/sdram.spade:103,9" *)
    logic[2:0] _e_1915;
    (* src = "src/sdram.spade:103,9" *)
    logic[15:0] __n2;
    (* src = "src/sdram.spade:103,9" *)
    logic[2:0] __n3;
    logic _e_2897;
    localparam[0:0] _e_2898 = 1;
    localparam[0:0] _e_2899 = 1;
    logic _e_2900;
    logic _e_2901;
    (* src = "src/sdram.spade:103,32" *)
    logic[2:0] _e_1919;
    (* src = "src/sdram.spade:104,9" *)
    logic[2:0] _e_1920;
    (* src = "src/sdram.spade:104,9" *)
    logic[15:0] __n4;
    (* src = "src/sdram.spade:104,9" *)
    logic[2:0] __n5;
    logic _e_2904;
    localparam[0:0] _e_2905 = 1;
    localparam[0:0] _e_2906 = 1;
    logic _e_2907;
    logic _e_2908;
    (* src = "src/sdram.spade:104,36" *)
    logic[2:0] _e_1924;
    (* src = "src/sdram.spade:105,9" *)
    logic[2:0] _e_1925;
    (* src = "src/sdram.spade:105,9" *)
    logic[15:0] __n6;
    (* src = "src/sdram.spade:105,9" *)
    logic[2:0] __n7;
    logic _e_2911;
    localparam[0:0] _e_2912 = 1;
    localparam[0:0] _e_2913 = 1;
    logic _e_2914;
    logic _e_2915;
    (* src = "src/sdram.spade:105,33" *)
    logic[2:0] _e_1929;
    (* src = "src/sdram.spade:106,9" *)
    logic[2:0] _e_1930;
    (* src = "src/sdram.spade:106,9" *)
    logic[15:0] _e_1931;
    (* src = "src/sdram.spade:106,9" *)
    logic[2:0] _e_1932;
    logic _e_2918;
    localparam[15:0] _e_2920 = 0;
    logic _e_2919;
    logic _e_2922;
    logic _e_2923;
    logic _e_2924;
    (* src = "src/sdram.spade:106,37" *)
    logic[2:0] _e_1934;
    (* src = "src/sdram.spade:107,9" *)
    logic[2:0] _e_1935;
    (* src = "src/sdram.spade:107,9" *)
    logic[15:0] _e_1936;
    (* src = "src/sdram.spade:107,9" *)
    logic[2:0] __n8;
    logic _e_2927;
    localparam[15:0] _e_2929 = 0;
    logic _e_2928;
    localparam[0:0] _e_2930 = 1;
    logic _e_2931;
    logic _e_2932;
    (* src = "src/sdram.spade:107,32" *)
    logic[2:0] _e_1939;
    (* src = "src/sdram.spade:108,9" *)
    logic[2:0] _e_1940;
    (* src = "src/sdram.spade:108,9" *)
    logic[15:0] __n9;
    (* src = "src/sdram.spade:108,9" *)
    logic[2:0] __n10;
    logic _e_2935;
    localparam[0:0] _e_2936 = 1;
    localparam[0:0] _e_2937 = 1;
    logic _e_2938;
    logic _e_2939;
    (* src = "src/sdram.spade:108,32" *)
    logic[2:0] _e_1944;
    (* src = "src/sdram.spade:109,9" *)
    logic[2:0] _e_1945;
    (* src = "src/sdram.spade:109,9" *)
    logic[15:0] __n11;
    (* src = "src/sdram.spade:109,9" *)
    logic[2:0] __n12;
    logic _e_2942;
    localparam[0:0] _e_2943 = 1;
    localparam[0:0] _e_2944 = 1;
    logic _e_2945;
    logic _e_2946;
    (* src = "src/sdram.spade:109,35" *)
    logic[2:0] _e_1949;
    (* src = "src/sdram.spade:101,24" *)
    logic[2:0] sp_state ;
    (* src = "src/sdram.spade:112,33" *)
    logic[2:0] __n13;
    logic _e_2948;
    (* src = "src/sdram.spade:113,27" *)
    logic[15:0] _e_1957;
    localparam[15:0] _e_1959 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1956;
    localparam[15:0] _e_1961 = 0;
    (* src = "src/sdram.spade:113,59" *)
    logic[15:0] _e_1965;
    localparam[15:0] _e_1967 = 1;
    (* src = "src/sdram.spade:113,59" *)
    logic[16:0] _e_1964;
    (* src = "src/sdram.spade:113,53" *)
    logic[15:0] _e_1963;
    (* src = "src/sdram.spade:113,24" *)
    logic[15:0] _e_1955;
    logic _e_2950;
    (* src = "src/sdram.spade:114,25" *)
    logic[15:0] _e_1969;
    logic _e_2952;
    (* src = "src/sdram.spade:115,27" *)
    logic[15:0] _e_1974;
    localparam[15:0] _e_1976 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1973;
    localparam[15:0] _e_1978 = 0;
    (* src = "src/sdram.spade:115,59" *)
    logic[15:0] _e_1982;
    localparam[15:0] _e_1984 = 1;
    (* src = "src/sdram.spade:115,59" *)
    logic[16:0] _e_1981;
    (* src = "src/sdram.spade:115,53" *)
    logic[15:0] _e_1980;
    (* src = "src/sdram.spade:115,24" *)
    logic[15:0] _e_1972;
    localparam[0:0] _e_2953 = 1;
    (* src = "src/sdram.spade:116,14" *)
    logic[15:0] _e_1986;
    (* src = "src/sdram.spade:112,27" *)
    logic[15:0] sp_timer ;
    (* src = "src/sdram.spade:119,31" *)
    logic[2:0] __n14;
    logic _e_2955;
    localparam[0:0] _e_1993 = 1;
    localparam[0:0] _e_2956 = 1;
    localparam[0:0] _e_1995 = 0;
    (* src = "src/sdram.spade:119,25" *)
    logic sp_issuing ;
    (* src = "src/sdram.spade:123,30" *)
    logic[2:0] __n15;
    logic _e_2958;
    localparam[0:0] _e_2001 = 1;
    localparam[0:0] _e_2959 = 1;
    localparam[0:0] _e_2003 = 0;
    (* src = "src/sdram.spade:123,24" *)
    logic sp_is_act ;
    (* src = "src/sdram.spade:124,30" *)
    logic[2:0] __n16;
    logic _e_2961;
    localparam[0:0] _e_2009 = 1;
    localparam[0:0] _e_2962 = 1;
    localparam[0:0] _e_2011 = 0;
    (* src = "src/sdram.spade:124,24" *)
    logic sp_is_pre ;
    (* src = "src/sdram.spade:125,30" *)
    logic[2:0] __n17;
    logic _e_2964;
    localparam[0:0] _e_2017 = 1;
    localparam[0:0] _e_2965 = 1;
    localparam[0:0] _e_2019 = 0;
    (* src = "src/sdram.spade:125,24" *)
    logic sp_is_ref ;
    (* src = "src/sdram.spade:127,45" *)
    logic[2:0] _e_2025;
    localparam[2:0] _e_2027 = 0;
    (* src = "<compiler dir>/core/ops.spade:58,9" *)
    logic _e_3317;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3321;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3322;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3320;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3319;
    (* src = "src/sdram.spade:128,15" *)
    logic[2:0] _e_2031;
    localparam[2:0] _e_2033 = 1;
    (* src = "src/sdram.spade:128,15" *)
    logic[3:0] _e_2030;
    (* src = "src/sdram.spade:128,9" *)
    logic[2:0] _e_2029;
    (* src = "src/sdram.spade:130,9" *)
    logic[2:0] _e_2035;
    (* src = "src/sdram.spade:127,30" *)
    logic[2:0] sp_init_step ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3331;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3332;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3330;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2039;
    localparam[0:0] _e_2043 = 1;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3341;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3342;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3340;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_2047;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3351;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3352;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3350;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3349;
    localparam[0:0] _e_2051 = 0;
    (* src = "src/sdram.spade:138,9" *)
    logic _e_2053;
    (* src = "src/sdram.spade:135,12" *)
    logic _e_2044;
    (* src = "src/sdram.spade:133,28" *)
    logic sp_open_valid ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3361;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3362;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3360;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3359;
    (* src = "src/sdram.spade:141,67" *)
    logic[1:0] _e_2063;
    (* src = "src/sdram.spade:141,30" *)
    logic[1:0] sp_open_bank ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3371;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3372;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3370;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2067;
    (* src = "src/sdram.spade:142,66" *)
    logic[12:0] _e_2073;
    (* src = "src/sdram.spade:142,30" *)
    logic[12:0] sp_open_row ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3381;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3382;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3380;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2077;
    localparam[15:0] _e_2081 = 0;
    (* src = "src/sdram.spade:146,15" *)
    logic[15:0] _e_2084;
    localparam[15:0] _e_2086 = 900;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3389;
    localparam[15:0] _e_2088 = 900;
    (* src = "src/sdram.spade:149,15" *)
    logic[15:0] _e_2092;
    localparam[15:0] _e_2094 = 1;
    (* src = "src/sdram.spade:149,15" *)
    logic[16:0] _e_2091;
    (* src = "src/sdram.spade:149,9" *)
    logic[15:0] _e_2090;
    (* src = "src/sdram.spade:146,12" *)
    logic[15:0] _e_2082;
    (* src = "src/sdram.spade:144,26" *)
    logic[15:0] sp_refi ;
    (* src = "src/sdram.spade:152,5" *)
    logic[56:0] _e_2096;
    assign _e_1822 = sp_c [15:0];
    assign sp_refresh_due  = _e_1822 >= _e_1824;
    assign _e_1828 = sp_c [31];
    assign _e_1831 = sp_c [30:29];
    assign _e_1830 = _e_1831 == sp_bank ;
    assign _e_3287 = {_e_1828};
    assign _e_3288 = {_e_1830};
    assign _e_3286 = _e_3287 & _e_3288;
    assign _e_3285 = _e_3286;
    assign _e_1835 = sp_c [28:16];
    assign _e_3295 = _e_1835 == sp_row ;
    assign _e_3299 = {_e_3285};
    assign _e_3300 = {_e_3295};
    assign _e_3298 = _e_3299 & _e_3300;
    assign sp_row_hit  = _e_3298;
    assign _e_1841 = sp_c [34:32];
    assign _e_1840 = _e_1841 != _e_1843;
    assign _e_1847 = sp_c [34:32];
    assign _e_3309 = _e_1847 == _e_1849;
    assign _e_1851 = {3'd4};
    assign _e_1854 = sp_c [34:32];
    assign _e_1853 = _e_1854 == _e_1856;
    assign _e_1858 = {3'd6};
    assign _e_1860 = {3'd5};
    assign _e_1852 = _e_1853 ? _e_1858 : _e_1860;
    assign _e_1845 = _e_3309 ? _e_1851 : _e_1852;
    assign _e_1865 = sp_c [31];
    assign _e_1868 = {3'd4};
    assign _e_1870 = {3'd5};
    assign _e_1864 = _e_1865 ? _e_1868 : _e_1870;
    assign _e_1880 = {3'd3};
    assign _e_1882 = {3'd2};
    assign _e_1877 = sp_req_write  ? _e_1880 : _e_1882;
    assign _e_1884 = sp_c [31];
    assign _e_1887 = {3'd4};
    assign _e_1889 = {3'd1};
    assign _e_1883 = _e_1884 ? _e_1887 : _e_1889;
    assign _e_1874 = sp_row_hit  ? _e_1877 : _e_1883;
    assign _e_1891 = {3'd0};
    assign _e_1871 = sp_req_valid  ? _e_1874 : _e_1891;
    assign _e_1861 = sp_refresh_due  ? _e_1864 : _e_1871;
    assign sp_chosen  = _e_1840 ? _e_1845 : _e_1861;
    assign sp_anon  = sp_c [56:54];
    assign _e_2885 = sp_anon [2:0] == 3'd1;
    assign _e_1899 = sp_c [53:51];
    always_comb begin
        priority casez ({_e_2885, _e_2886})
            2'b1?: sp_op  = sp_chosen ;
            2'b01: sp_op  = _e_1899;
            2'b?: sp_op  = 3'dx;
        endcase
    end
    assign _e_1904 = sp_c [56:54];
    assign _e_1906 = sp_c [50:35];
    assign _e_1908 = sp_c [53:51];
    assign _e_1938 = {_e_1904, _e_1906, _e_1908};
    assign _e_1910 = _e_1938[21:19];
    assign _e_1911 = _e_1938[18:3];
    assign __n1 = _e_1938[2:0];
    assign _e_2889 = _e_1910[2:0] == 3'd0;
    assign _e_2890 = _e_1911 == _e_2891;
    assign _e_2893 = _e_2889 && _e_2890;
    assign _e_2894 = _e_2893 && _e_2892;
    assign _e_1914 = {3'd1};
    assign _e_1915 = _e_1938[21:19];
    assign __n2 = _e_1938[18:3];
    assign __n3 = _e_1938[2:0];
    assign _e_2897 = _e_1915[2:0] == 3'd0;
    assign _e_2900 = _e_2897 && _e_2898;
    assign _e_2901 = _e_2900 && _e_2899;
    assign _e_1919 = {3'd0};
    assign _e_1920 = _e_1938[21:19];
    assign __n4 = _e_1938[18:3];
    assign __n5 = _e_1938[2:0];
    assign _e_2904 = _e_1920[2:0] == 3'd1;
    assign _e_2907 = _e_2904 && _e_2905;
    assign _e_2908 = _e_2907 && _e_2906;
    assign _e_1924 = {3'd2};
    assign _e_1925 = _e_1938[21:19];
    assign __n6 = _e_1938[18:3];
    assign __n7 = _e_1938[2:0];
    assign _e_2911 = _e_1925[2:0] == 3'd2;
    assign _e_2914 = _e_2911 && _e_2912;
    assign _e_2915 = _e_2914 && _e_2913;
    assign _e_1929 = {3'd3};
    assign _e_1930 = _e_1938[21:19];
    assign _e_1931 = _e_1938[18:3];
    assign _e_1932 = _e_1938[2:0];
    assign _e_2918 = _e_1930[2:0] == 3'd3;
    assign _e_2919 = _e_1931 == _e_2920;
    assign _e_2922 = _e_1932[2:0] == 3'd2;
    assign _e_2923 = _e_2918 && _e_2919;
    assign _e_2924 = _e_2923 && _e_2922;
    assign _e_1934 = {3'd4};
    assign _e_1935 = _e_1938[21:19];
    assign _e_1936 = _e_1938[18:3];
    assign __n8 = _e_1938[2:0];
    assign _e_2927 = _e_1935[2:0] == 3'd3;
    assign _e_2928 = _e_1936 == _e_2929;
    assign _e_2931 = _e_2927 && _e_2928;
    assign _e_2932 = _e_2931 && _e_2930;
    assign _e_1939 = {3'd1};
    assign _e_1940 = _e_1938[21:19];
    assign __n9 = _e_1938[18:3];
    assign __n10 = _e_1938[2:0];
    assign _e_2935 = _e_1940[2:0] == 3'd3;
    assign _e_2938 = _e_2935 && _e_2936;
    assign _e_2939 = _e_2938 && _e_2937;
    assign _e_1944 = {3'd3};
    assign _e_1945 = _e_1938[21:19];
    assign __n11 = _e_1938[18:3];
    assign __n12 = _e_1938[2:0];
    assign _e_2942 = _e_1945[2:0] == 3'd4;
    assign _e_2945 = _e_2942 && _e_2943;
    assign _e_2946 = _e_2945 && _e_2944;
    assign _e_1949 = {3'd1};
    always_comb begin
        priority casez ({_e_2894, _e_2901, _e_2908, _e_2915, _e_2924, _e_2932, _e_2939, _e_2946})
            8'b1???????: sp_state  = _e_1914;
            8'b01??????: sp_state  = _e_1919;
            8'b001?????: sp_state  = _e_1924;
            8'b0001????: sp_state  = _e_1929;
            8'b00001???: sp_state  = _e_1934;
            8'b000001??: sp_state  = _e_1939;
            8'b0000001?: sp_state  = _e_1944;
            8'b00000001: sp_state  = _e_1949;
            8'b?: sp_state  = 3'dx;
        endcase
    end
    assign __n13 = sp_c [56:54];
    assign _e_2948 = __n13[2:0] == 3'd0;
    assign _e_1957 = sp_c [50:35];
    assign _e_1956 = _e_1957 == _e_1959;
    assign _e_1965 = sp_c [50:35];
    assign _e_1964 = _e_1965 - _e_1967;
    assign _e_1963 = _e_1964[15:0];
    assign _e_1955 = _e_1956 ? _e_1961 : _e_1963;
    assign _e_2950 = __n13[2:0] == 3'd2;
    (* src = "src/sdram.spade:114,25" *)
    
    sp_pocket_spade_sdram_delay_of  sp_delay_of_0 (.op_i(sp_op ), .output__(_e_1969));
    assign _e_2952 = __n13[2:0] == 3'd3;
    assign _e_1974 = sp_c [50:35];
    assign _e_1973 = _e_1974 == _e_1976;
    assign _e_1982 = sp_c [50:35];
    assign _e_1981 = _e_1982 - _e_1984;
    assign _e_1980 = _e_1981[15:0];
    assign _e_1972 = _e_1973 ? _e_1978 : _e_1980;
    assign _e_1986 = sp_c [50:35];
    always_comb begin
        priority casez ({_e_2948, _e_2950, _e_2952, _e_2953})
            4'b1???: sp_timer  = _e_1955;
            4'b01??: sp_timer  = _e_1969;
            4'b001?: sp_timer  = _e_1972;
            4'b0001: sp_timer  = _e_1986;
            4'b?: sp_timer  = 16'dx;
        endcase
    end
    assign __n14 = sp_c [56:54];
    assign _e_2955 = __n14[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2955, _e_2956})
            2'b1?: sp_issuing  = _e_1993;
            2'b01: sp_issuing  = _e_1995;
            2'b?: sp_issuing  = 1'dx;
        endcase
    end
    assign __n15 = sp_c [53:51];
    assign _e_2958 = __n15[2:0] == 3'd1;
    always_comb begin
        priority casez ({_e_2958, _e_2959})
            2'b1?: sp_is_act  = _e_2001;
            2'b01: sp_is_act  = _e_2003;
            2'b?: sp_is_act  = 1'dx;
        endcase
    end
    assign __n16 = sp_c [53:51];
    assign _e_2961 = __n16[2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2961, _e_2962})
            2'b1?: sp_is_pre  = _e_2009;
            2'b01: sp_is_pre  = _e_2011;
            2'b?: sp_is_pre  = 1'dx;
        endcase
    end
    assign __n17 = sp_c [53:51];
    assign _e_2964 = __n17[2:0] == 3'd5;
    always_comb begin
        priority casez ({_e_2964, _e_2965})
            2'b1?: sp_is_ref  = _e_2017;
            2'b01: sp_is_ref  = _e_2019;
            2'b?: sp_is_ref  = 1'dx;
        endcase
    end
    assign _e_2025 = sp_c [34:32];
    assign _e_3317 = _e_2025 != _e_2027;
    assign _e_3321 = {sp_issuing };
    assign _e_3322 = {_e_3317};
    assign _e_3320 = _e_3321 & _e_3322;
    assign _e_3319 = _e_3320;
    assign _e_2031 = sp_c [34:32];
    assign _e_2030 = _e_2031 - _e_2033;
    assign _e_2029 = _e_2030[2:0];
    assign _e_2035 = sp_c [34:32];
    assign sp_init_step  = _e_3319 ? _e_2029 : _e_2035;
    assign _e_3331 = {sp_issuing };
    assign _e_3332 = {sp_is_act };
    assign _e_3330 = _e_3331 & _e_3332;
    assign _e_2039 = _e_3330;
    assign _e_3341 = {sp_is_pre };
    assign _e_3342 = {sp_is_ref };
    assign _e_3340 = _e_3341 | _e_3342;
    assign _e_2047 = _e_3340;
    assign _e_3351 = {sp_issuing };
    assign _e_3352 = {_e_2047};
    assign _e_3350 = _e_3351 & _e_3352;
    assign _e_3349 = _e_3350;
    assign _e_2053 = sp_c [31];
    assign _e_2044 = _e_3349 ? _e_2051 : _e_2053;
    assign sp_open_valid  = _e_2039 ? _e_2043 : _e_2044;
    assign _e_3361 = {sp_issuing };
    assign _e_3362 = {sp_is_act };
    assign _e_3360 = _e_3361 & _e_3362;
    assign _e_3359 = _e_3360;
    assign _e_2063 = sp_c [30:29];
    assign sp_open_bank  = _e_3359 ? sp_bank  : _e_2063;
    assign _e_3371 = {sp_issuing };
    assign _e_3372 = {sp_is_act };
    assign _e_3370 = _e_3371 & _e_3372;
    assign _e_2067 = _e_3370;
    assign _e_2073 = sp_c [28:16];
    assign sp_open_row  = _e_2067 ? sp_row  : _e_2073;
    assign _e_3381 = {sp_issuing };
    assign _e_3382 = {sp_is_ref };
    assign _e_3380 = _e_3381 & _e_3382;
    assign _e_2077 = _e_3380;
    assign _e_2084 = sp_c [15:0];
    assign _e_3389 = _e_2084 >= _e_2086;
    assign _e_2092 = sp_c [15:0];
    assign _e_2091 = _e_2092 + _e_2094;
    assign _e_2090 = _e_2091[15:0];
    assign _e_2082 = _e_3389 ? _e_2088 : _e_2090;
    assign sp_refi  = _e_2077 ? _e_2081 : _e_2082;
    assign _e_2096 = {sp_state , sp_op , sp_timer , sp_init_step , sp_open_valid , sp_open_bank , sp_open_row , sp_refi };
    assign output__ = _e_2096;
endmodule


module sdram (
        input clk_i,
        input rst_i,
        input req_valid_i,
        input req_write_i,
        input[24:0] req_addr_i,
        input[15:0] req_wdata_i,
        input[1:0] req_be_i,
        input[15:0] dq_in_i,
        output[56:0] output__
    );
    `COCOTB_CODE( sdram )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_rst ;
    assign sp_rst  = rst_i;
    logic sp_req_valid ;
    assign sp_req_valid  = req_valid_i;
    logic sp_req_write ;
    assign sp_req_write  = req_write_i;
    logic[24:0] sp_req_addr ;
    assign sp_req_addr  = req_addr_i;
    logic[15:0] sp_req_wdata ;
    assign sp_req_wdata  = req_wdata_i;
    logic[1:0] sp_req_be ;
    assign sp_req_be  = req_be_i;
    logic[15:0] sp_dq_in ;
    assign sp_dq_in  = dq_in_i;
    localparam[24:0] _e_2109 = 1;
    (* src = "src/sdram.spade:167,32" *)
    logic[24:0] _e_2107;
    (* src = "src/sdram.spade:167,26" *)
    logic[24:0] sp_word ;
    (* src = "src/sdram.spade:168,25" *)
    logic[9:0] sp_col ;
    localparam[24:0] _e_2117 = 10;
    (* src = "src/sdram.spade:169,31" *)
    logic[24:0] _e_2115;
    (* src = "src/sdram.spade:169,25" *)
    logic[12:0] sp_row ;
    localparam[24:0] _e_2122 = 23;
    (* src = "src/sdram.spade:170,31" *)
    logic[24:0] _e_2120;
    (* src = "src/sdram.spade:170,25" *)
    logic[1:0] sp_bank ;
    (* src = "src/sdram.spade:173,16" *)
    logic[2:0] _e_2128;
    (* src = "src/sdram.spade:174,13" *)
    logic[2:0] _e_2129;
    localparam[15:0] _e_2130 = 15000;
    localparam[2:0] _e_2131 = 4;
    localparam[0:0] _e_2132 = 0;
    localparam[1:0] _e_2133 = 0;
    localparam[12:0] _e_2134 = 0;
    localparam[15:0] _e_2135 = 0;
    (* src = "src/sdram.spade:172,33" *)
    logic[56:0] _e_2127;
    (* src = "src/sdram.spade:181,10" *)
    logic[56:0] _e_2136;
    (* src = "src/sdram.spade:172,14" *)
    reg[56:0] sp_c ;
    localparam[15:0] _e_2145 = 0;
    (* src = "src/sdram.spade:184,54" *)
    logic[2:0] sp_anon ;
    logic _e_2845;
    localparam[0:0] _e_2846 = 1;
    (* src = "src/sdram.spade:184,48" *)
    logic[15:0] _e_2146;
    (* src = "src/sdram.spade:184,14" *)
    reg[15:0] sp_rdata_r ;
    localparam[0:0] _e_2156 = 0;
    (* src = "src/sdram.spade:188,55" *)
    logic[2:0] __n1;
    logic _e_2848;
    localparam[0:0] _e_2161 = 1;
    localparam[0:0] _e_2849 = 1;
    localparam[0:0] _e_2163 = 0;
    (* src = "src/sdram.spade:188,49" *)
    logic _e_2157;
    (* src = "src/sdram.spade:188,14" *)
    reg sp_rvalid_r ;
    (* src = "src/sdram.spade:193,31" *)
    logic[2:0] __n2;
    logic _e_2851;
    localparam[0:0] _e_2168 = 1;
    localparam[0:0] _e_2852 = 1;
    localparam[0:0] _e_2170 = 0;
    (* src = "src/sdram.spade:193,25" *)
    logic sp_issuing ;
    (* src = "src/sdram.spade:197,29" *)
    logic[2:0] __n3;
    logic _e_2854;
    localparam[0:0] _e_2176 = 1;
    localparam[0:0] _e_2855 = 1;
    localparam[0:0] _e_2178 = 0;
    (* src = "src/sdram.spade:197,23" *)
    logic sp_is_wr ;
    (* src = "src/sdram.spade:198,29" *)
    logic[2:0] __n4;
    logic _e_2857;
    localparam[0:0] _e_2184 = 1;
    localparam[0:0] _e_2858 = 1;
    localparam[0:0] _e_2186 = 0;
    (* src = "src/sdram.spade:198,23" *)
    logic sp_is_rd ;
    (* src = "src/sdram.spade:201,32" *)
    logic[2:0] _e_2196;
    logic _e_2860;
    localparam[0:0] _e_2193 = 0;
    localparam[0:0] _e_2194 = 0;
    localparam[0:0] _e_2195 = 0;
    (* src = "src/sdram.spade:202,20" *)
    logic[2:0] _e_2192;
    logic _e_2862;
    localparam[0:0] _e_2198 = 1;
    localparam[0:0] _e_2199 = 0;
    localparam[0:0] _e_2200 = 0;
    (* src = "src/sdram.spade:203,20" *)
    logic[2:0] _e_2197;
    logic _e_2864;
    localparam[0:0] _e_2203 = 0;
    localparam[0:0] _e_2204 = 1;
    localparam[0:0] _e_2205 = 0;
    (* src = "src/sdram.spade:204,19" *)
    logic[2:0] _e_2202;
    logic _e_2866;
    localparam[0:0] _e_2208 = 0;
    localparam[0:0] _e_2209 = 1;
    localparam[0:0] _e_2210 = 1;
    (* src = "src/sdram.spade:205,19" *)
    logic[2:0] _e_2207;
    logic _e_2868;
    localparam[0:0] _e_2213 = 1;
    localparam[0:0] _e_2214 = 0;
    localparam[0:0] _e_2215 = 1;
    (* src = "src/sdram.spade:206,20" *)
    logic[2:0] _e_2212;
    logic _e_2870;
    localparam[0:0] _e_2218 = 1;
    localparam[0:0] _e_2219 = 1;
    localparam[0:0] _e_2220 = 0;
    (* src = "src/sdram.spade:207,20" *)
    logic[2:0] _e_2217;
    logic _e_2872;
    localparam[0:0] _e_2223 = 1;
    localparam[0:0] _e_2224 = 1;
    localparam[0:0] _e_2225 = 1;
    (* src = "src/sdram.spade:208,21" *)
    logic[2:0] _e_2222;
    (* src = "src/sdram.spade:201,26" *)
    logic[2:0] _e_2229;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_ras ;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_cas ;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_we ;
    logic[12:0] sp_col13 ;
    (* src = "src/sdram.spade:212,36" *)
    logic[2:0] __n5;
    logic _e_2874;
    localparam[12:0] _e_2237 = 49;
    logic _e_2876;
    localparam[12:0] _e_2239 = 1024;
    logic _e_2878;
    logic _e_2880;
    logic _e_2882;
    localparam[0:0] _e_2883 = 1;
    localparam[12:0] _e_2247 = 0;
    (* src = "src/sdram.spade:212,30" *)
    logic[12:0] sp_out_addr ;
    localparam[12:0] _e_2255 = 0;
    (* src = "src/sdram.spade:224,15" *)
    logic[12:0] _e_2250;
    (* src = "src/sdram.spade:225,40" *)
    logic[1:0] _e_2261;
    (* src = "src/sdram.spade:225,13" *)
    logic[1:0] _e_2256;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3393;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3394;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3392;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2264;
    localparam[1:0] _e_2270 = 3;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3401;
    localparam[1:0] _e_2272 = 0;
    logic[1:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:285,34" *)
    logic[1:0] _e_3405;
    logic[1:0] _e_3404;
    (* src = "src/sdram.spade:228,48" *)
    logic[1:0] _e_2274;
    (* src = "src/sdram.spade:228,14" *)
    logic[1:0] _e_2267;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3411;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3412;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3410;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2278;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3421;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3420;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2277;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3429;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3430;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3428;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3427;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3439;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3438;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3437;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3447;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3448;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3446;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2286;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3457;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3456;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2285;
    localparam[0:0] _e_2289 = 0;
    localparam[0:0] _e_2290 = 1;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3465;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3466;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3464;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3463;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3475;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3476;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3474;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3473;
    (* src = "src/sdram.spade:223,5" *)
    logic[56:0] _e_2249;
    assign _e_2107 = sp_req_addr  >> _e_2109;
    assign sp_word  = _e_2107[24:0];
    assign sp_col  = sp_word [9:0];
    assign _e_2115 = sp_word  >> _e_2117;
    assign sp_row  = _e_2115[12:0];
    assign _e_2120 = sp_word  >> _e_2122;
    assign sp_bank  = _e_2120[1:0];
    assign _e_2128 = {3'd0};
    assign _e_2129 = {3'd0};
    assign _e_2127 = {_e_2128, _e_2129, _e_2130, _e_2131, _e_2132, _e_2133, _e_2134, _e_2135};
    (* src = "src/sdram.spade:181,10" *)
    
    sp_pocket_spade_sdram_step  sp_step_0 (.c_i(sp_c ), .bank_i(sp_bank ), .row_i(sp_row ), .req_valid_i(sp_req_valid ), .req_write_i(sp_req_write ), .output__(_e_2136));
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_c  <= _e_2127;
        end
        else begin
            sp_c  <= _e_2136;
        end
    end
    assign sp_anon  = sp_c [56:54];
    assign _e_2845 = sp_anon [2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2845, _e_2846})
            2'b1?: _e_2146 = sp_dq_in ;
            2'b01: _e_2146 = sp_rdata_r ;
            2'b?: _e_2146 = 16'dx;
        endcase
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_rdata_r  <= _e_2145;
        end
        else begin
            sp_rdata_r  <= _e_2146;
        end
    end
    assign __n1 = sp_c [56:54];
    assign _e_2848 = __n1[2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2848, _e_2849})
            2'b1?: _e_2157 = _e_2161;
            2'b01: _e_2157 = _e_2163;
            2'b?: _e_2157 = 1'dx;
        endcase
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_rvalid_r  <= _e_2156;
        end
        else begin
            sp_rvalid_r  <= _e_2157;
        end
    end
    assign __n2 = sp_c [56:54];
    assign _e_2851 = __n2[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2851, _e_2852})
            2'b1?: sp_issuing  = _e_2168;
            2'b01: sp_issuing  = _e_2170;
            2'b?: sp_issuing  = 1'dx;
        endcase
    end
    assign __n3 = sp_c [53:51];
    assign _e_2854 = __n3[2:0] == 3'd3;
    always_comb begin
        priority casez ({_e_2854, _e_2855})
            2'b1?: sp_is_wr  = _e_2176;
            2'b01: sp_is_wr  = _e_2178;
            2'b?: sp_is_wr  = 1'dx;
        endcase
    end
    assign __n4 = sp_c [53:51];
    assign _e_2857 = __n4[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2857, _e_2858})
            2'b1?: sp_is_rd  = _e_2184;
            2'b01: sp_is_rd  = _e_2186;
            2'b?: sp_is_rd  = 1'dx;
        endcase
    end
    assign _e_2196 = sp_c [53:51];
    assign _e_2860 = _e_2196[2:0] == 3'd0;
    assign _e_2192 = {_e_2193, _e_2194, _e_2195};
    assign _e_2862 = _e_2196[2:0] == 3'd1;
    assign _e_2197 = {_e_2198, _e_2199, _e_2200};
    assign _e_2864 = _e_2196[2:0] == 3'd2;
    assign _e_2202 = {_e_2203, _e_2204, _e_2205};
    assign _e_2866 = _e_2196[2:0] == 3'd3;
    assign _e_2207 = {_e_2208, _e_2209, _e_2210};
    assign _e_2868 = _e_2196[2:0] == 3'd4;
    assign _e_2212 = {_e_2213, _e_2214, _e_2215};
    assign _e_2870 = _e_2196[2:0] == 3'd5;
    assign _e_2217 = {_e_2218, _e_2219, _e_2220};
    assign _e_2872 = _e_2196[2:0] == 3'd6;
    assign _e_2222 = {_e_2223, _e_2224, _e_2225};
    always_comb begin
        priority casez ({_e_2860, _e_2862, _e_2864, _e_2866, _e_2868, _e_2870, _e_2872})
            7'b1??????: _e_2229 = _e_2192;
            7'b01?????: _e_2229 = _e_2197;
            7'b001????: _e_2229 = _e_2202;
            7'b0001???: _e_2229 = _e_2207;
            7'b00001??: _e_2229 = _e_2212;
            7'b000001?: _e_2229 = _e_2217;
            7'b0000001: _e_2229 = _e_2222;
            7'b?: _e_2229 = 3'dx;
        endcase
    end
    assign sp_ras  = _e_2229[2];
    assign sp_cas  = _e_2229[1];
    assign sp_we  = _e_2229[0];
    assign sp_col13  = {3'b0, sp_col };
    assign __n5 = sp_c [53:51];
    assign _e_2874 = __n5[2:0] == 3'd6;
    assign _e_2876 = __n5[2:0] == 3'd4;
    assign _e_2878 = __n5[2:0] == 3'd1;
    assign _e_2880 = __n5[2:0] == 3'd2;
    assign _e_2882 = __n5[2:0] == 3'd3;
    always_comb begin
        priority casez ({_e_2874, _e_2876, _e_2878, _e_2880, _e_2882, _e_2883})
            6'b1?????: sp_out_addr  = _e_2237;
            6'b01????: sp_out_addr  = _e_2239;
            6'b001???: sp_out_addr  = sp_row ;
            6'b0001??: sp_out_addr  = sp_col13 ;
            6'b00001?: sp_out_addr  = sp_col13 ;
            6'b000001: sp_out_addr  = _e_2247;
            6'b?: sp_out_addr  = 13'dx;
        endcase
    end
    assign _e_2250 = sp_issuing  ? sp_out_addr  : _e_2255;
    assign _e_2261 = sp_c [30:29];
    assign _e_2256 = sp_issuing  ? sp_bank  : _e_2261;
    assign _e_3393 = {sp_issuing };
    assign _e_3394 = {sp_is_wr };
    assign _e_3392 = _e_3393 & _e_3394;
    assign _e_2264 = _e_3392;
    assign _e_3401 = sp_req_be  == _e_2270;
    assign sp_bits  = sp_req_be ;
    assign _e_3405 = ~sp_bits ;
    assign _e_3404 = _e_3405;
    assign _e_2274 = _e_3404[1:0];
    assign _e_2267 = _e_3401 ? _e_2272 : _e_2274;
    assign _e_3411 = {sp_issuing };
    assign _e_3412 = {sp_ras };
    assign _e_3410 = _e_3411 & _e_3412;
    assign _e_2278 = _e_3410;
    assign _e_3421 = {_e_2278};
    assign _e_3420 = ~_e_3421;
    assign _e_2277 = _e_3420;
    assign _e_3429 = {sp_issuing };
    assign _e_3430 = {sp_cas };
    assign _e_3428 = _e_3429 & _e_3430;
    assign _e_3427 = _e_3428;
    assign _e_3439 = {_e_3427};
    assign _e_3438 = ~_e_3439;
    assign _e_3437 = _e_3438;
    assign _e_3447 = {sp_issuing };
    assign _e_3448 = {sp_we };
    assign _e_3446 = _e_3447 & _e_3448;
    assign _e_2286 = _e_3446;
    assign _e_3457 = {_e_2286};
    assign _e_3456 = ~_e_3457;
    assign _e_2285 = _e_3456;
    assign _e_3465 = {sp_is_rd };
    assign _e_3466 = {sp_is_wr };
    assign _e_3464 = _e_3465 | _e_3466;
    assign _e_3463 = _e_3464;
    assign _e_3475 = {sp_issuing };
    assign _e_3476 = {_e_3463};
    assign _e_3474 = _e_3475 & _e_3476;
    assign _e_3473 = _e_3474;
    assign _e_2249 = {_e_2250, _e_2256, sp_req_wdata , _e_2264, _e_2267, _e_2277, _e_3437, _e_2285, _e_2289, _e_2290, _e_3473, sp_rdata_r , sp_rvalid_r };
    assign output__ = _e_2249;
endmodule


module sp_pocket_spade_pixel  (
        input[9:0] x_i,
        input[9:0] y_i,
        input[7:0] frame_i,
        output[23:0] output__
    );
    `COCOTB_CODE( pocket_spade::pixel )
    logic[9:0] sp_x ;
    assign sp_x  = x_i;
    logic[9:0] sp_y ;
    assign sp_y  = y_i;
    logic[7:0] sp_frame ;
    assign sp_frame  = frame_i;
    (* src = "src/main.spade:24,23" *)
    logic[7:0] sp_x8 ;
    (* src = "src/main.spade:25,23" *)
    logic[7:0] sp_y8 ;
    (* src = "src/main.spade:26,6" *)
    logic[7:0] _e_2306;
    (* src = "src/main.spade:26,23" *)
    logic[7:0] _e_2311;
    (* src = "src/main.spade:26,23" *)
    logic[7:0] _e_2310;
    (* src = "src/main.spade:26,5" *)
    logic[23:0] _e_2305;
    assign sp_x8  = sp_x [7:0];
    assign sp_y8  = sp_y [7:0];
    (* src = "src/main.spade:26,6" *)
    
    sp_core_ops_impl_76_wrapping_add_1638  sp_wrapping_add_0 (.self_i(sp_x8 ), .rhs_i(sp_frame ), .output__(_e_2306));
    (* src = "src/main.spade:26,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1638  sp_wrapping_add_1 (.self_i(sp_x8 ), .rhs_i(sp_y8 ), .output__(_e_2311));
    (* src = "src/main.spade:26,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1638  sp_wrapping_add_2 (.self_i(_e_2311), .rhs_i(sp_frame ), .output__(_e_2310));
    assign _e_2305 = {_e_2306, sp_y8 , _e_2310};
    assign output__ = _e_2305;
endmodule


module video (
        input clk_i,
        input rst_i,
        output[26:0] output__
    );
    `COCOTB_CODE( video )
    logic sp_clk ;
    assign sp_clk  = clk_i;
    logic sp_rst ;
    assign sp_rst  = rst_i;
    localparam[9:0] _e_2319 = 0;
    localparam[9:0] _e_2323 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2321;
    localparam[9:0] _e_2325 = 0;
    localparam[9:0] _e_2330 = 1;
    (* src = "src/main.spade:32,73" *)
    logic[9:0] _e_2328;
    (* src = "src/main.spade:32,67" *)
    logic[9:0] _e_2327;
    (* src = "src/main.spade:32,42" *)
    logic[9:0] _e_2320;
    (* src = "src/main.spade:32,14" *)
    reg[9:0] sp_x ;
    localparam[9:0] _e_2334 = 0;
    localparam[9:0] _e_2338 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2336;
    localparam[9:0] _e_2343 = 511;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2341;
    localparam[9:0] _e_2345 = 0;
    localparam[9:0] _e_2350 = 1;
    (* src = "src/main.spade:34,40" *)
    logic[9:0] _e_2348;
    (* src = "src/main.spade:34,34" *)
    logic[9:0] _e_2347;
    (* src = "src/main.spade:34,9" *)
    logic[9:0] _e_2340;
    (* src = "src/main.spade:33,42" *)
    logic[9:0] _e_2335;
    (* src = "src/main.spade:33,14" *)
    reg[9:0] sp_y ;
    localparam[7:0] _e_2356 = 0;
    localparam[9:0] _e_2361 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2359;
    localparam[9:0] _e_2364 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3491;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3495;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3496;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3494;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2358;
    localparam[7:0] _e_2369 = 1;
    (* src = "src/main.spade:39,41" *)
    logic[7:0] _e_2367;
    (* src = "src/main.spade:39,35" *)
    logic[7:0] _e_2366;
    (* src = "src/main.spade:39,9" *)
    logic[7:0] _e_2357;
    (* src = "src/main.spade:38,14" *)
    reg[7:0] sp_frame ;
    localparam[9:0] _e_2377 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3503;
    localparam[9:0] _e_2380 = 330;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_3505;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3509;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3510;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3508;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3507;
    localparam[9:0] _e_2383 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_2381;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3521;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3522;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3520;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3519;
    localparam[9:0] _e_2386 = 250;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_3529;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3533;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3534;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3532;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_visible ;
    localparam[9:0] _e_2394 = 10;
    (* src = "src/main.spade:44,15" *)
    logic[9:0] _e_2392;
    localparam[9:0] _e_2397 = 10;
    (* src = "src/main.spade:44,24" *)
    logic[9:0] _e_2395;
    (* src = "src/main.spade:44,9" *)
    logic[23:0] _e_2391;
    localparam[7:0] _e_2401 = 0;
    localparam[7:0] _e_2402 = 0;
    localparam[7:0] _e_2403 = 0;
    (* src = "src/main.spade:46,9" *)
    logic[23:0] _e_2400;
    (* src = "src/main.spade:43,21" *)
    logic[23:0] _e_2407;
    (* src = "src/main.spade:43,9" *)
    logic[7:0] sp_r ;
    (* src = "src/main.spade:43,9" *)
    logic[7:0] sp_g ;
    (* src = "src/main.spade:43,9" *)
    logic[7:0] sp_b ;
    localparam[7:0] _e_2411 = 0;
    (* src = "src/main.spade:51,14" *)
    reg[7:0] sp_r_out ;
    localparam[7:0] _e_2416 = 0;
    (* src = "src/main.spade:52,14" *)
    reg[7:0] sp_g_out ;
    localparam[7:0] _e_2421 = 0;
    (* src = "src/main.spade:53,14" *)
    reg[7:0] sp_b_out ;
    localparam[0:0] _e_2426 = 0;
    (* src = "src/main.spade:55,14" *)
    reg sp_de_out ;
    localparam[0:0] _e_2431 = 0;
    localparam[9:0] _e_2435 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3541;
    localparam[9:0] _e_2438 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3543;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3547;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3548;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3546;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3545;
    (* src = "src/main.spade:56,14" *)
    reg sp_vs_out ;
    localparam[0:0] _e_2442 = 0;
    localparam[9:0] _e_2445 = 3;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3555;
    (* src = "src/main.spade:57,14" *)
    reg sp_hs_out ;
    (* src = "src/main.spade:59,5" *)
    logic[26:0] _e_2446;
    assign _e_2321 = sp_x  == _e_2323;
    (* src = "src/main.spade:32,73" *)
    
    sp_core_ops_impl_76_wrapping_add_1643  sp_wrapping_add_0 (.self_i(sp_x ), .rhs_i(_e_2330), .output__(_e_2328));
    assign _e_2327 = _e_2328[9:0];
    assign _e_2320 = _e_2321 ? _e_2325 : _e_2327;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_x  <= _e_2319;
        end
        else begin
            sp_x  <= _e_2320;
        end
    end
    assign _e_2336 = sp_x  == _e_2338;
    assign _e_2341 = sp_y  == _e_2343;
    (* src = "src/main.spade:34,40" *)
    
    sp_core_ops_impl_76_wrapping_add_1643  sp_wrapping_add_1 (.self_i(sp_y ), .rhs_i(_e_2350), .output__(_e_2348));
    assign _e_2347 = _e_2348[9:0];
    assign _e_2340 = _e_2341 ? _e_2345 : _e_2347;
    assign _e_2335 = _e_2336 ? _e_2340 : sp_y ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_y  <= _e_2334;
        end
        else begin
            sp_y  <= _e_2335;
        end
    end
    assign _e_2359 = sp_x  == _e_2361;
    assign _e_3491 = sp_y  == _e_2364;
    assign _e_3495 = {_e_2359};
    assign _e_3496 = {_e_3491};
    assign _e_3494 = _e_3495 & _e_3496;
    assign _e_2358 = _e_3494;
    (* src = "src/main.spade:39,41" *)
    
    sp_core_ops_impl_76_wrapping_add_1638  sp_wrapping_add_2 (.self_i(sp_frame ), .rhs_i(_e_2369), .output__(_e_2367));
    assign _e_2366 = _e_2367[7:0];
    assign _e_2357 = _e_2358 ? _e_2366 : sp_frame ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_frame  <= _e_2356;
        end
        else begin
            sp_frame  <= _e_2357;
        end
    end
    assign _e_3503 = sp_x  >= _e_2377;
    assign _e_3505 = sp_x  < _e_2380;
    assign _e_3509 = {_e_3503};
    assign _e_3510 = {_e_3505};
    assign _e_3508 = _e_3509 & _e_3510;
    assign _e_3507 = _e_3508;
    assign _e_2381 = sp_y  >= _e_2383;
    assign _e_3521 = {_e_3507};
    assign _e_3522 = {_e_2381};
    assign _e_3520 = _e_3521 & _e_3522;
    assign _e_3519 = _e_3520;
    assign _e_3529 = sp_y  < _e_2386;
    assign _e_3533 = {_e_3519};
    assign _e_3534 = {_e_3529};
    assign _e_3532 = _e_3533 & _e_3534;
    assign sp_visible  = _e_3532;
    (* src = "src/main.spade:44,15" *)
    
    sp_core_ops_impl_78_wrapping_sub_1651  sp_wrapping_sub_0 (.self_i(sp_x ), .rhs_i(_e_2394), .output__(_e_2392));
    (* src = "src/main.spade:44,24" *)
    
    sp_core_ops_impl_78_wrapping_sub_1651  sp_wrapping_sub_1 (.self_i(sp_y ), .rhs_i(_e_2397), .output__(_e_2395));
    (* src = "src/main.spade:44,9" *)
    
    sp_pocket_spade_pixel  sp_pixel_0 (.x_i(_e_2392), .y_i(_e_2395), .frame_i(sp_frame ), .output__(_e_2391));
    assign _e_2400 = {_e_2401, _e_2402, _e_2403};
    assign _e_2407 = sp_visible  ? _e_2391 : _e_2400;
    assign sp_r  = _e_2407[23:16];
    assign sp_g  = _e_2407[15:8];
    assign sp_b  = _e_2407[7:0];
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_r_out  <= _e_2411;
        end
        else begin
            sp_r_out  <= sp_r ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_g_out  <= _e_2416;
        end
        else begin
            sp_g_out  <= sp_g ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_b_out  <= _e_2421;
        end
        else begin
            sp_b_out  <= sp_b ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_de_out  <= _e_2426;
        end
        else begin
            sp_de_out  <= sp_visible ;
        end
    end
    assign _e_3541 = sp_x  == _e_2435;
    assign _e_3543 = sp_y  == _e_2438;
    assign _e_3547 = {_e_3541};
    assign _e_3548 = {_e_3543};
    assign _e_3546 = _e_3547 & _e_3548;
    assign _e_3545 = _e_3546;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_vs_out  <= _e_2431;
        end
        else begin
            sp_vs_out  <= _e_3545;
        end
    end
    assign _e_3555 = sp_x  == _e_2445;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_hs_out  <= _e_2442;
        end
        else begin
            sp_hs_out  <= _e_3555;
        end
    end
    assign _e_2446 = {sp_r_out , sp_g_out , sp_b_out , sp_de_out , sp_vs_out , sp_hs_out };
    assign output__ = _e_2446;
endmodule


module sp_std_conv_impl_10_as_clock  (
        input self_i,
        output output__
    );
    `COCOTB_CODE( std::conv::impl#10::as_clock )
    logic sp_self ;
    assign sp_self  = self_i;
    logic _e_870;
    assign _e_870 = sp_self ;
    assign output__ = _e_870;
endmodule


module sp_std_conv_impl_10_as_uint  (
        input self_i,
        output output__
    );
    `COCOTB_CODE( std::conv::impl#10::as_uint )
    logic sp_self ;
    assign sp_self  = self_i;
    logic _e_874;
    assign _e_874 = sp_self ;
    assign output__ = _e_874;
endmodule


module sp_std_conv_impl_11_as_bool  (
        input self_i,
        output output__
    );
    `COCOTB_CODE( std::conv::impl#11::as_bool )
    logic sp_self ;
    assign sp_self  = self_i;
    logic _e_885;
    assign _e_885 = sp_self ;
    assign output__ = _e_885;
endmodule


module sp_std_conv_impl_12_as_bool  (
        input self_i,
        output output__
    );
    `COCOTB_CODE( std::conv::impl#12::as_bool )
    logic sp_self ;
    assign sp_self  = self_i;
    logic _e_893;
    assign _e_893 = sp_self ;
    assign output__ = _e_893;
endmodule


module sp_std_default_impl_17_default  (
        output output__
    );
    `COCOTB_CODE( std::default::impl#17::default )
    localparam[0:0] _e_969 = 0;
    assign output__ = _e_969;
endmodule


module sp_std_default_impl_18_default  (
        
    );
    `COCOTB_CODE( std::default::impl#18::default )
    
endmodule


module sp_core_ops_impl_76_wrapping_add_1638  (
        input[7:0] self_i,
        input[7:0] rhs_i,
        output[7:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1638] )
    logic[7:0] sp_self ;
    assign sp_self  = self_i;
    logic[7:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[8:0] _e_2593;
    logic[8:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[7:0] _e_2598;
    logic[7:0] _e_2597;
    assign _e_2593 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2593;
    assign _e_2598 = sp_bits [7-:8];
    assign _e_2597 = _e_2598;
    assign output__ = _e_2597;
endmodule


module sp_core_ops_impl_76_wrapping_add_1643  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1643] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[10:0] _e_2593;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[9:0] _e_2598;
    logic[9:0] _e_2597;
    assign _e_2593 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2593;
    assign _e_2598 = sp_bits [9-:10];
    assign _e_2597 = _e_2598;
    assign output__ = _e_2597;
endmodule


module sp_core_ops_impl_78_wrapping_sub_1651  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#78::wrapping_sub[1651] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:188,62" *)
    logic[10:0] _e_2615;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:189,34" *)
    logic[9:0] _e_2620;
    logic[9:0] _e_2619;
    assign _e_2615 = sp_self  - sp_rhs ;
    assign sp_bits  = _e_2615;
    assign _e_2620 = sp_bits [9-:10];
    assign _e_2619 = _e_2620;
    assign output__ = _e_2619;
endmodule

`default_nettype none