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


module sp_std_cdc_sync2_1626  (
        input clk_i,
        input input_i,
        output output__
    );
    `COCOTB_CODE( std::cdc::sync2[1626] )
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
    
    sp_std_cdc_sync2_1626  sp_sync2_0 (.clk_i(sp_clk ), .input_i(sp_input ), .output__(_e_542));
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
    logic _e_3074;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3073;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_1068;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3082;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3083;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3081;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1066;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_3074 = {sp_old_value };
    assign _e_3073 = ~_e_3074;
    assign _e_1068 = _e_3073;
    assign _e_3082 = {sp_value };
    assign _e_3083 = {_e_1068};
    assign _e_3081 = _e_3082 & _e_3083;
    assign _e_1066 = _e_3081;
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
    logic _e_3092;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3091;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_1075;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3100;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3101;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3099;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3098;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_3092 = {sp_value };
    assign _e_3091 = ~_e_3092;
    assign _e_1075 = _e_3091;
    assign _e_3100 = {_e_1075};
    assign _e_3101 = {sp_old_value };
    assign _e_3099 = _e_3100 & _e_3101;
    assign _e_3098 = _e_3099;
    assign output__ = _e_3098;
endmodule


module sp_pocket_spade_sdram_delay_of  (
        input[2:0] op_i,
        output[15:0] output__
    );
    `COCOTB_CODE( pocket_spade::sdram::delay_of )
    logic[2:0] sp_op ;
    assign sp_op  = op_i;
    logic _e_2781;
    localparam[15:0] _e_1757 = 2;
    logic _e_2783;
    localparam[15:0] _e_1759 = 2;
    logic _e_2785;
    localparam[15:0] _e_1761 = 2;
    logic _e_2787;
    localparam[15:0] _e_1763 = 2;
    logic _e_2789;
    localparam[15:0] _e_1765 = 8;
    logic _e_2791;
    localparam[15:0] _e_1767 = 2;
    logic _e_2793;
    localparam[15:0] _e_1769 = 1;
    (* src = "src/sdram.spade:63,5" *)
    logic[15:0] _e_1754;
    assign _e_2781 = sp_op [2:0] == 3'd1;
    assign _e_2783 = sp_op [2:0] == 3'd2;
    assign _e_2785 = sp_op [2:0] == 3'd3;
    assign _e_2787 = sp_op [2:0] == 3'd4;
    assign _e_2789 = sp_op [2:0] == 3'd5;
    assign _e_2791 = sp_op [2:0] == 3'd6;
    assign _e_2793 = sp_op [2:0] == 3'd0;
    always_comb begin
        priority casez ({_e_2781, _e_2783, _e_2785, _e_2787, _e_2789, _e_2791, _e_2793})
            7'b1??????: _e_1754 = _e_1757;
            7'b01?????: _e_1754 = _e_1759;
            7'b001????: _e_1754 = _e_1761;
            7'b0001???: _e_1754 = _e_1763;
            7'b00001??: _e_1754 = _e_1765;
            7'b000001?: _e_1754 = _e_1767;
            7'b0000001: _e_1754 = _e_1769;
            7'b?: _e_1754 = 16'dx;
        endcase
    end
    assign output__ = _e_1754;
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
    logic[15:0] _e_1772;
    localparam[15:0] _e_1774 = 500;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic sp_refresh_due ;
    (* src = "src/sdram.spade:78,25" *)
    logic _e_1778;
    (* src = "src/sdram.spade:78,42" *)
    logic[1:0] _e_1781;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3110;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3114;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3115;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3113;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1777;
    (* src = "src/sdram.spade:78,67" *)
    logic[12:0] _e_1785;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1784;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3126;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3127;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3125;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_row_hit ;
    (* src = "src/sdram.spade:80,25" *)
    logic[2:0] _e_1791;
    localparam[2:0] _e_1793 = 0;
    (* src = "<compiler dir>/core/ops.spade:58,9" *)
    logic _e_3134;
    (* src = "src/sdram.spade:81,12" *)
    logic[2:0] _e_1797;
    localparam[2:0] _e_1799 = 4;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1796;
    (* src = "src/sdram.spade:81,31" *)
    logic[2:0] _e_1801;
    (* src = "src/sdram.spade:81,49" *)
    logic[2:0] _e_1804;
    localparam[2:0] _e_1806 = 1;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1803;
    (* src = "src/sdram.spade:81,68" *)
    logic[2:0] _e_1808;
    (* src = "src/sdram.spade:81,86" *)
    logic[2:0] _e_1810;
    (* src = "src/sdram.spade:81,46" *)
    logic[2:0] _e_1802;
    (* src = "src/sdram.spade:81,9" *)
    logic[2:0] _e_1795;
    (* src = "src/sdram.spade:83,12" *)
    logic _e_1815;
    (* src = "src/sdram.spade:83,27" *)
    logic[2:0] _e_1818;
    (* src = "src/sdram.spade:83,44" *)
    logic[2:0] _e_1820;
    (* src = "src/sdram.spade:83,9" *)
    logic[2:0] _e_1814;
    (* src = "src/sdram.spade:86,28" *)
    logic[2:0] _e_1830;
    (* src = "src/sdram.spade:86,44" *)
    logic[2:0] _e_1832;
    (* src = "src/sdram.spade:86,13" *)
    logic[2:0] _e_1827;
    (* src = "src/sdram.spade:87,19" *)
    logic _e_1834;
    (* src = "src/sdram.spade:88,13" *)
    logic[2:0] _e_1837;
    (* src = "src/sdram.spade:90,13" *)
    logic[2:0] _e_1839;
    (* src = "src/sdram.spade:87,16" *)
    logic[2:0] _e_1833;
    (* src = "src/sdram.spade:85,9" *)
    logic[2:0] _e_1824;
    (* src = "src/sdram.spade:93,9" *)
    logic[2:0] _e_1841;
    (* src = "src/sdram.spade:84,12" *)
    logic[2:0] _e_1821;
    (* src = "src/sdram.spade:82,12" *)
    logic[2:0] _e_1811;
    (* src = "src/sdram.spade:80,22" *)
    logic[2:0] sp_chosen ;
    (* src = "src/sdram.spade:96,24" *)
    logic[2:0] sp_anon ;
    logic _e_2835;
    localparam[0:0] _e_2836 = 1;
    (* src = "src/sdram.spade:98,14" *)
    logic[2:0] _e_1849;
    (* src = "src/sdram.spade:96,18" *)
    logic[2:0] sp_op ;
    (* src = "src/sdram.spade:101,31" *)
    logic[2:0] _e_1854;
    (* src = "src/sdram.spade:101,40" *)
    logic[15:0] _e_1856;
    (* src = "src/sdram.spade:101,49" *)
    logic[2:0] _e_1858;
    (* src = "src/sdram.spade:101,30" *)
    logic[21:0] _e_1853;
    (* src = "src/sdram.spade:102,9" *)
    logic[2:0] _e_1860;
    (* src = "src/sdram.spade:102,9" *)
    logic[15:0] _e_1861;
    (* src = "src/sdram.spade:102,9" *)
    logic[2:0] __n1;
    logic _e_2839;
    localparam[15:0] _e_2841 = 0;
    logic _e_2840;
    localparam[0:0] _e_2842 = 1;
    logic _e_2843;
    logic _e_2844;
    (* src = "src/sdram.spade:102,32" *)
    logic[2:0] _e_1864;
    (* src = "src/sdram.spade:103,9" *)
    logic[2:0] _e_1865;
    (* src = "src/sdram.spade:103,9" *)
    logic[15:0] __n2;
    (* src = "src/sdram.spade:103,9" *)
    logic[2:0] __n3;
    logic _e_2847;
    localparam[0:0] _e_2848 = 1;
    localparam[0:0] _e_2849 = 1;
    logic _e_2850;
    logic _e_2851;
    (* src = "src/sdram.spade:103,32" *)
    logic[2:0] _e_1869;
    (* src = "src/sdram.spade:104,9" *)
    logic[2:0] _e_1870;
    (* src = "src/sdram.spade:104,9" *)
    logic[15:0] __n4;
    (* src = "src/sdram.spade:104,9" *)
    logic[2:0] __n5;
    logic _e_2854;
    localparam[0:0] _e_2855 = 1;
    localparam[0:0] _e_2856 = 1;
    logic _e_2857;
    logic _e_2858;
    (* src = "src/sdram.spade:104,36" *)
    logic[2:0] _e_1874;
    (* src = "src/sdram.spade:105,9" *)
    logic[2:0] _e_1875;
    (* src = "src/sdram.spade:105,9" *)
    logic[15:0] __n6;
    (* src = "src/sdram.spade:105,9" *)
    logic[2:0] __n7;
    logic _e_2861;
    localparam[0:0] _e_2862 = 1;
    localparam[0:0] _e_2863 = 1;
    logic _e_2864;
    logic _e_2865;
    (* src = "src/sdram.spade:105,33" *)
    logic[2:0] _e_1879;
    (* src = "src/sdram.spade:106,9" *)
    logic[2:0] _e_1880;
    (* src = "src/sdram.spade:106,9" *)
    logic[15:0] _e_1881;
    (* src = "src/sdram.spade:106,9" *)
    logic[2:0] _e_1882;
    logic _e_2868;
    localparam[15:0] _e_2870 = 0;
    logic _e_2869;
    logic _e_2872;
    logic _e_2873;
    logic _e_2874;
    (* src = "src/sdram.spade:106,37" *)
    logic[2:0] _e_1884;
    (* src = "src/sdram.spade:107,9" *)
    logic[2:0] _e_1885;
    (* src = "src/sdram.spade:107,9" *)
    logic[15:0] _e_1886;
    (* src = "src/sdram.spade:107,9" *)
    logic[2:0] __n8;
    logic _e_2877;
    localparam[15:0] _e_2879 = 0;
    logic _e_2878;
    localparam[0:0] _e_2880 = 1;
    logic _e_2881;
    logic _e_2882;
    (* src = "src/sdram.spade:107,32" *)
    logic[2:0] _e_1889;
    (* src = "src/sdram.spade:108,9" *)
    logic[2:0] _e_1890;
    (* src = "src/sdram.spade:108,9" *)
    logic[15:0] __n9;
    (* src = "src/sdram.spade:108,9" *)
    logic[2:0] __n10;
    logic _e_2885;
    localparam[0:0] _e_2886 = 1;
    localparam[0:0] _e_2887 = 1;
    logic _e_2888;
    logic _e_2889;
    (* src = "src/sdram.spade:108,32" *)
    logic[2:0] _e_1894;
    (* src = "src/sdram.spade:109,9" *)
    logic[2:0] _e_1895;
    (* src = "src/sdram.spade:109,9" *)
    logic[15:0] __n11;
    (* src = "src/sdram.spade:109,9" *)
    logic[2:0] __n12;
    logic _e_2892;
    localparam[0:0] _e_2893 = 1;
    localparam[0:0] _e_2894 = 1;
    logic _e_2895;
    logic _e_2896;
    (* src = "src/sdram.spade:109,35" *)
    logic[2:0] _e_1899;
    (* src = "src/sdram.spade:101,24" *)
    logic[2:0] sp_state ;
    (* src = "src/sdram.spade:112,33" *)
    logic[2:0] __n13;
    logic _e_2898;
    (* src = "src/sdram.spade:113,27" *)
    logic[15:0] _e_1907;
    localparam[15:0] _e_1909 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1906;
    localparam[15:0] _e_1911 = 0;
    (* src = "src/sdram.spade:113,59" *)
    logic[15:0] _e_1915;
    localparam[15:0] _e_1917 = 1;
    (* src = "src/sdram.spade:113,59" *)
    logic[16:0] _e_1914;
    (* src = "src/sdram.spade:113,53" *)
    logic[15:0] _e_1913;
    (* src = "src/sdram.spade:113,24" *)
    logic[15:0] _e_1905;
    logic _e_2900;
    (* src = "src/sdram.spade:114,25" *)
    logic[15:0] _e_1919;
    logic _e_2902;
    (* src = "src/sdram.spade:115,27" *)
    logic[15:0] _e_1924;
    localparam[15:0] _e_1926 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1923;
    localparam[15:0] _e_1928 = 0;
    (* src = "src/sdram.spade:115,59" *)
    logic[15:0] _e_1932;
    localparam[15:0] _e_1934 = 1;
    (* src = "src/sdram.spade:115,59" *)
    logic[16:0] _e_1931;
    (* src = "src/sdram.spade:115,53" *)
    logic[15:0] _e_1930;
    (* src = "src/sdram.spade:115,24" *)
    logic[15:0] _e_1922;
    localparam[0:0] _e_2903 = 1;
    (* src = "src/sdram.spade:116,14" *)
    logic[15:0] _e_1936;
    (* src = "src/sdram.spade:112,27" *)
    logic[15:0] sp_timer ;
    (* src = "src/sdram.spade:119,31" *)
    logic[2:0] __n14;
    logic _e_2905;
    localparam[0:0] _e_1943 = 1;
    localparam[0:0] _e_2906 = 1;
    localparam[0:0] _e_1945 = 0;
    (* src = "src/sdram.spade:119,25" *)
    logic sp_issuing ;
    (* src = "src/sdram.spade:123,30" *)
    logic[2:0] __n15;
    logic _e_2908;
    localparam[0:0] _e_1951 = 1;
    localparam[0:0] _e_2909 = 1;
    localparam[0:0] _e_1953 = 0;
    (* src = "src/sdram.spade:123,24" *)
    logic sp_is_act ;
    (* src = "src/sdram.spade:124,30" *)
    logic[2:0] __n16;
    logic _e_2911;
    localparam[0:0] _e_1959 = 1;
    localparam[0:0] _e_2912 = 1;
    localparam[0:0] _e_1961 = 0;
    (* src = "src/sdram.spade:124,24" *)
    logic sp_is_pre ;
    (* src = "src/sdram.spade:125,30" *)
    logic[2:0] __n17;
    logic _e_2914;
    localparam[0:0] _e_1967 = 1;
    localparam[0:0] _e_2915 = 1;
    localparam[0:0] _e_1969 = 0;
    (* src = "src/sdram.spade:125,24" *)
    logic sp_is_ref ;
    (* src = "src/sdram.spade:127,45" *)
    logic[2:0] _e_1975;
    localparam[2:0] _e_1977 = 0;
    (* src = "<compiler dir>/core/ops.spade:58,9" *)
    logic _e_3144;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3148;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3149;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3147;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1972;
    (* src = "src/sdram.spade:128,15" *)
    logic[2:0] _e_1981;
    localparam[2:0] _e_1983 = 1;
    (* src = "src/sdram.spade:128,15" *)
    logic[3:0] _e_1980;
    (* src = "src/sdram.spade:128,9" *)
    logic[2:0] _e_1979;
    (* src = "src/sdram.spade:130,9" *)
    logic[2:0] _e_1985;
    (* src = "src/sdram.spade:127,30" *)
    logic[2:0] sp_init_step ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3158;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3159;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3157;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3156;
    localparam[0:0] _e_1993 = 1;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3168;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3169;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3167;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3166;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3178;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3179;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3177;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1995;
    localparam[0:0] _e_2001 = 0;
    (* src = "src/sdram.spade:138,9" *)
    logic _e_2003;
    (* src = "src/sdram.spade:135,12" *)
    logic _e_1994;
    (* src = "src/sdram.spade:133,28" *)
    logic sp_open_valid ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3188;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3189;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3187;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2007;
    (* src = "src/sdram.spade:141,67" *)
    logic[1:0] _e_2013;
    (* src = "src/sdram.spade:141,30" *)
    logic[1:0] sp_open_bank ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3198;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3199;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3197;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2017;
    (* src = "src/sdram.spade:142,66" *)
    logic[12:0] _e_2023;
    (* src = "src/sdram.spade:142,30" *)
    logic[12:0] sp_open_row ;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3208;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3209;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3207;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2027;
    localparam[15:0] _e_2031 = 0;
    (* src = "src/sdram.spade:146,15" *)
    logic[15:0] _e_2034;
    localparam[15:0] _e_2036 = 900;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3216;
    localparam[15:0] _e_2038 = 900;
    (* src = "src/sdram.spade:149,15" *)
    logic[15:0] _e_2042;
    localparam[15:0] _e_2044 = 1;
    (* src = "src/sdram.spade:149,15" *)
    logic[16:0] _e_2041;
    (* src = "src/sdram.spade:149,9" *)
    logic[15:0] _e_2040;
    (* src = "src/sdram.spade:146,12" *)
    logic[15:0] _e_2032;
    (* src = "src/sdram.spade:144,26" *)
    logic[15:0] sp_refi ;
    (* src = "src/sdram.spade:152,5" *)
    logic[56:0] _e_2046;
    assign _e_1772 = sp_c [15:0];
    assign sp_refresh_due  = _e_1772 >= _e_1774;
    assign _e_1778 = sp_c [31];
    assign _e_1781 = sp_c [30:29];
    assign _e_3110 = _e_1781 == sp_bank ;
    assign _e_3114 = {_e_1778};
    assign _e_3115 = {_e_3110};
    assign _e_3113 = _e_3114 & _e_3115;
    assign _e_1777 = _e_3113;
    assign _e_1785 = sp_c [28:16];
    assign _e_1784 = _e_1785 == sp_row ;
    assign _e_3126 = {_e_1777};
    assign _e_3127 = {_e_1784};
    assign _e_3125 = _e_3126 & _e_3127;
    assign sp_row_hit  = _e_3125;
    assign _e_1791 = sp_c [34:32];
    assign _e_3134 = _e_1791 != _e_1793;
    assign _e_1797 = sp_c [34:32];
    assign _e_1796 = _e_1797 == _e_1799;
    assign _e_1801 = {3'd4};
    assign _e_1804 = sp_c [34:32];
    assign _e_1803 = _e_1804 == _e_1806;
    assign _e_1808 = {3'd6};
    assign _e_1810 = {3'd5};
    assign _e_1802 = _e_1803 ? _e_1808 : _e_1810;
    assign _e_1795 = _e_1796 ? _e_1801 : _e_1802;
    assign _e_1815 = sp_c [31];
    assign _e_1818 = {3'd4};
    assign _e_1820 = {3'd5};
    assign _e_1814 = _e_1815 ? _e_1818 : _e_1820;
    assign _e_1830 = {3'd3};
    assign _e_1832 = {3'd2};
    assign _e_1827 = sp_req_write  ? _e_1830 : _e_1832;
    assign _e_1834 = sp_c [31];
    assign _e_1837 = {3'd4};
    assign _e_1839 = {3'd1};
    assign _e_1833 = _e_1834 ? _e_1837 : _e_1839;
    assign _e_1824 = sp_row_hit  ? _e_1827 : _e_1833;
    assign _e_1841 = {3'd0};
    assign _e_1821 = sp_req_valid  ? _e_1824 : _e_1841;
    assign _e_1811 = sp_refresh_due  ? _e_1814 : _e_1821;
    assign sp_chosen  = _e_3134 ? _e_1795 : _e_1811;
    assign sp_anon  = sp_c [56:54];
    assign _e_2835 = sp_anon [2:0] == 3'd1;
    assign _e_1849 = sp_c [53:51];
    always_comb begin
        priority casez ({_e_2835, _e_2836})
            2'b1?: sp_op  = sp_chosen ;
            2'b01: sp_op  = _e_1849;
            2'b?: sp_op  = 3'dx;
        endcase
    end
    assign _e_1854 = sp_c [56:54];
    assign _e_1856 = sp_c [50:35];
    assign _e_1858 = sp_c [53:51];
    assign _e_1853 = {_e_1854, _e_1856, _e_1858};
    assign _e_1860 = _e_1853[21:19];
    assign _e_1861 = _e_1853[18:3];
    assign __n1 = _e_1853[2:0];
    assign _e_2839 = _e_1860[2:0] == 3'd0;
    assign _e_2840 = _e_1861 == _e_2841;
    assign _e_2843 = _e_2839 && _e_2840;
    assign _e_2844 = _e_2843 && _e_2842;
    assign _e_1864 = {3'd1};
    assign _e_1865 = _e_1853[21:19];
    assign __n2 = _e_1853[18:3];
    assign __n3 = _e_1853[2:0];
    assign _e_2847 = _e_1865[2:0] == 3'd0;
    assign _e_2850 = _e_2847 && _e_2848;
    assign _e_2851 = _e_2850 && _e_2849;
    assign _e_1869 = {3'd0};
    assign _e_1870 = _e_1853[21:19];
    assign __n4 = _e_1853[18:3];
    assign __n5 = _e_1853[2:0];
    assign _e_2854 = _e_1870[2:0] == 3'd1;
    assign _e_2857 = _e_2854 && _e_2855;
    assign _e_2858 = _e_2857 && _e_2856;
    assign _e_1874 = {3'd2};
    assign _e_1875 = _e_1853[21:19];
    assign __n6 = _e_1853[18:3];
    assign __n7 = _e_1853[2:0];
    assign _e_2861 = _e_1875[2:0] == 3'd2;
    assign _e_2864 = _e_2861 && _e_2862;
    assign _e_2865 = _e_2864 && _e_2863;
    assign _e_1879 = {3'd3};
    assign _e_1880 = _e_1853[21:19];
    assign _e_1881 = _e_1853[18:3];
    assign _e_1882 = _e_1853[2:0];
    assign _e_2868 = _e_1880[2:0] == 3'd3;
    assign _e_2869 = _e_1881 == _e_2870;
    assign _e_2872 = _e_1882[2:0] == 3'd2;
    assign _e_2873 = _e_2868 && _e_2869;
    assign _e_2874 = _e_2873 && _e_2872;
    assign _e_1884 = {3'd4};
    assign _e_1885 = _e_1853[21:19];
    assign _e_1886 = _e_1853[18:3];
    assign __n8 = _e_1853[2:0];
    assign _e_2877 = _e_1885[2:0] == 3'd3;
    assign _e_2878 = _e_1886 == _e_2879;
    assign _e_2881 = _e_2877 && _e_2878;
    assign _e_2882 = _e_2881 && _e_2880;
    assign _e_1889 = {3'd1};
    assign _e_1890 = _e_1853[21:19];
    assign __n9 = _e_1853[18:3];
    assign __n10 = _e_1853[2:0];
    assign _e_2885 = _e_1890[2:0] == 3'd3;
    assign _e_2888 = _e_2885 && _e_2886;
    assign _e_2889 = _e_2888 && _e_2887;
    assign _e_1894 = {3'd3};
    assign _e_1895 = _e_1853[21:19];
    assign __n11 = _e_1853[18:3];
    assign __n12 = _e_1853[2:0];
    assign _e_2892 = _e_1895[2:0] == 3'd4;
    assign _e_2895 = _e_2892 && _e_2893;
    assign _e_2896 = _e_2895 && _e_2894;
    assign _e_1899 = {3'd1};
    always_comb begin
        priority casez ({_e_2844, _e_2851, _e_2858, _e_2865, _e_2874, _e_2882, _e_2889, _e_2896})
            8'b1???????: sp_state  = _e_1864;
            8'b01??????: sp_state  = _e_1869;
            8'b001?????: sp_state  = _e_1874;
            8'b0001????: sp_state  = _e_1879;
            8'b00001???: sp_state  = _e_1884;
            8'b000001??: sp_state  = _e_1889;
            8'b0000001?: sp_state  = _e_1894;
            8'b00000001: sp_state  = _e_1899;
            8'b?: sp_state  = 3'dx;
        endcase
    end
    assign __n13 = sp_c [56:54];
    assign _e_2898 = __n13[2:0] == 3'd0;
    assign _e_1907 = sp_c [50:35];
    assign _e_1906 = _e_1907 == _e_1909;
    assign _e_1915 = sp_c [50:35];
    assign _e_1914 = _e_1915 - _e_1917;
    assign _e_1913 = _e_1914[15:0];
    assign _e_1905 = _e_1906 ? _e_1911 : _e_1913;
    assign _e_2900 = __n13[2:0] == 3'd2;
    (* src = "src/sdram.spade:114,25" *)
    
    sp_pocket_spade_sdram_delay_of  sp_delay_of_0 (.op_i(sp_op ), .output__(_e_1919));
    assign _e_2902 = __n13[2:0] == 3'd3;
    assign _e_1924 = sp_c [50:35];
    assign _e_1923 = _e_1924 == _e_1926;
    assign _e_1932 = sp_c [50:35];
    assign _e_1931 = _e_1932 - _e_1934;
    assign _e_1930 = _e_1931[15:0];
    assign _e_1922 = _e_1923 ? _e_1928 : _e_1930;
    assign _e_1936 = sp_c [50:35];
    always_comb begin
        priority casez ({_e_2898, _e_2900, _e_2902, _e_2903})
            4'b1???: sp_timer  = _e_1905;
            4'b01??: sp_timer  = _e_1919;
            4'b001?: sp_timer  = _e_1922;
            4'b0001: sp_timer  = _e_1936;
            4'b?: sp_timer  = 16'dx;
        endcase
    end
    assign __n14 = sp_c [56:54];
    assign _e_2905 = __n14[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2905, _e_2906})
            2'b1?: sp_issuing  = _e_1943;
            2'b01: sp_issuing  = _e_1945;
            2'b?: sp_issuing  = 1'dx;
        endcase
    end
    assign __n15 = sp_c [53:51];
    assign _e_2908 = __n15[2:0] == 3'd1;
    always_comb begin
        priority casez ({_e_2908, _e_2909})
            2'b1?: sp_is_act  = _e_1951;
            2'b01: sp_is_act  = _e_1953;
            2'b?: sp_is_act  = 1'dx;
        endcase
    end
    assign __n16 = sp_c [53:51];
    assign _e_2911 = __n16[2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2911, _e_2912})
            2'b1?: sp_is_pre  = _e_1959;
            2'b01: sp_is_pre  = _e_1961;
            2'b?: sp_is_pre  = 1'dx;
        endcase
    end
    assign __n17 = sp_c [53:51];
    assign _e_2914 = __n17[2:0] == 3'd5;
    always_comb begin
        priority casez ({_e_2914, _e_2915})
            2'b1?: sp_is_ref  = _e_1967;
            2'b01: sp_is_ref  = _e_1969;
            2'b?: sp_is_ref  = 1'dx;
        endcase
    end
    assign _e_1975 = sp_c [34:32];
    assign _e_3144 = _e_1975 != _e_1977;
    assign _e_3148 = {sp_issuing };
    assign _e_3149 = {_e_3144};
    assign _e_3147 = _e_3148 & _e_3149;
    assign _e_1972 = _e_3147;
    assign _e_1981 = sp_c [34:32];
    assign _e_1980 = _e_1981 - _e_1983;
    assign _e_1979 = _e_1980[2:0];
    assign _e_1985 = sp_c [34:32];
    assign sp_init_step  = _e_1972 ? _e_1979 : _e_1985;
    assign _e_3158 = {sp_issuing };
    assign _e_3159 = {sp_is_act };
    assign _e_3157 = _e_3158 & _e_3159;
    assign _e_3156 = _e_3157;
    assign _e_3168 = {sp_is_pre };
    assign _e_3169 = {sp_is_ref };
    assign _e_3167 = _e_3168 | _e_3169;
    assign _e_3166 = _e_3167;
    assign _e_3178 = {sp_issuing };
    assign _e_3179 = {_e_3166};
    assign _e_3177 = _e_3178 & _e_3179;
    assign _e_1995 = _e_3177;
    assign _e_2003 = sp_c [31];
    assign _e_1994 = _e_1995 ? _e_2001 : _e_2003;
    assign sp_open_valid  = _e_3156 ? _e_1993 : _e_1994;
    assign _e_3188 = {sp_issuing };
    assign _e_3189 = {sp_is_act };
    assign _e_3187 = _e_3188 & _e_3189;
    assign _e_2007 = _e_3187;
    assign _e_2013 = sp_c [30:29];
    assign sp_open_bank  = _e_2007 ? sp_bank  : _e_2013;
    assign _e_3198 = {sp_issuing };
    assign _e_3199 = {sp_is_act };
    assign _e_3197 = _e_3198 & _e_3199;
    assign _e_2017 = _e_3197;
    assign _e_2023 = sp_c [28:16];
    assign sp_open_row  = _e_2017 ? sp_row  : _e_2023;
    assign _e_3208 = {sp_issuing };
    assign _e_3209 = {sp_is_ref };
    assign _e_3207 = _e_3208 & _e_3209;
    assign _e_2027 = _e_3207;
    assign _e_2034 = sp_c [15:0];
    assign _e_3216 = _e_2034 >= _e_2036;
    assign _e_2042 = sp_c [15:0];
    assign _e_2041 = _e_2042 + _e_2044;
    assign _e_2040 = _e_2041[15:0];
    assign _e_2032 = _e_3216 ? _e_2038 : _e_2040;
    assign sp_refi  = _e_2027 ? _e_2031 : _e_2032;
    assign _e_2046 = {sp_state , sp_op , sp_timer , sp_init_step , sp_open_valid , sp_open_bank , sp_open_row , sp_refi };
    assign output__ = _e_2046;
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
    localparam[24:0] _e_2059 = 1;
    (* src = "src/sdram.spade:167,32" *)
    logic[24:0] _e_2057;
    (* src = "src/sdram.spade:167,26" *)
    logic[24:0] sp_word ;
    (* src = "src/sdram.spade:168,25" *)
    logic[9:0] sp_col ;
    localparam[24:0] _e_2067 = 10;
    (* src = "src/sdram.spade:169,31" *)
    logic[24:0] _e_2065;
    (* src = "src/sdram.spade:169,25" *)
    logic[12:0] sp_row ;
    localparam[24:0] _e_2072 = 23;
    (* src = "src/sdram.spade:170,31" *)
    logic[24:0] _e_2070;
    (* src = "src/sdram.spade:170,25" *)
    logic[1:0] sp_bank ;
    (* src = "src/sdram.spade:173,16" *)
    logic[2:0] _e_2078;
    (* src = "src/sdram.spade:174,13" *)
    logic[2:0] _e_2079;
    localparam[15:0] _e_2080 = 15000;
    localparam[2:0] _e_2081 = 4;
    localparam[0:0] _e_2082 = 0;
    localparam[1:0] _e_2083 = 0;
    localparam[12:0] _e_2084 = 0;
    localparam[15:0] _e_2085 = 0;
    (* src = "src/sdram.spade:172,33" *)
    logic[56:0] _e_2077;
    (* src = "src/sdram.spade:181,10" *)
    logic[56:0] _e_2086;
    (* src = "src/sdram.spade:172,14" *)
    reg[56:0] sp_c ;
    localparam[15:0] _e_2095 = 0;
    (* src = "src/sdram.spade:184,54" *)
    logic[2:0] sp_anon ;
    logic _e_2795;
    localparam[0:0] _e_2796 = 1;
    (* src = "src/sdram.spade:184,48" *)
    logic[15:0] _e_2096;
    (* src = "src/sdram.spade:184,14" *)
    reg[15:0] sp_rdata_r ;
    localparam[0:0] _e_2106 = 0;
    (* src = "src/sdram.spade:188,55" *)
    logic[2:0] __n1;
    logic _e_2798;
    localparam[0:0] _e_2111 = 1;
    localparam[0:0] _e_2799 = 1;
    localparam[0:0] _e_2113 = 0;
    (* src = "src/sdram.spade:188,49" *)
    logic _e_2107;
    (* src = "src/sdram.spade:188,14" *)
    reg sp_rvalid_r ;
    (* src = "src/sdram.spade:193,31" *)
    logic[2:0] __n2;
    logic _e_2801;
    localparam[0:0] _e_2118 = 1;
    localparam[0:0] _e_2802 = 1;
    localparam[0:0] _e_2120 = 0;
    (* src = "src/sdram.spade:193,25" *)
    logic sp_issuing ;
    (* src = "src/sdram.spade:197,29" *)
    logic[2:0] __n3;
    logic _e_2804;
    localparam[0:0] _e_2126 = 1;
    localparam[0:0] _e_2805 = 1;
    localparam[0:0] _e_2128 = 0;
    (* src = "src/sdram.spade:197,23" *)
    logic sp_is_wr ;
    (* src = "src/sdram.spade:198,29" *)
    logic[2:0] __n4;
    logic _e_2807;
    localparam[0:0] _e_2134 = 1;
    localparam[0:0] _e_2808 = 1;
    localparam[0:0] _e_2136 = 0;
    (* src = "src/sdram.spade:198,23" *)
    logic sp_is_rd ;
    (* src = "src/sdram.spade:201,32" *)
    logic[2:0] _e_2166;
    logic _e_2810;
    localparam[0:0] _e_2143 = 0;
    localparam[0:0] _e_2144 = 0;
    localparam[0:0] _e_2145 = 0;
    (* src = "src/sdram.spade:202,20" *)
    logic[2:0] _e_2142;
    logic _e_2812;
    localparam[0:0] _e_2148 = 1;
    localparam[0:0] _e_2149 = 0;
    localparam[0:0] _e_2150 = 0;
    (* src = "src/sdram.spade:203,20" *)
    logic[2:0] _e_2147;
    logic _e_2814;
    localparam[0:0] _e_2153 = 0;
    localparam[0:0] _e_2154 = 1;
    localparam[0:0] _e_2155 = 0;
    (* src = "src/sdram.spade:204,19" *)
    logic[2:0] _e_2152;
    logic _e_2816;
    localparam[0:0] _e_2158 = 0;
    localparam[0:0] _e_2159 = 1;
    localparam[0:0] _e_2160 = 1;
    (* src = "src/sdram.spade:205,19" *)
    logic[2:0] _e_2157;
    logic _e_2818;
    localparam[0:0] _e_2163 = 1;
    localparam[0:0] _e_2164 = 0;
    localparam[0:0] _e_2165 = 1;
    (* src = "src/sdram.spade:206,20" *)
    logic[2:0] _e_2162;
    logic _e_2820;
    localparam[0:0] _e_2168 = 1;
    localparam[0:0] _e_2169 = 1;
    localparam[0:0] _e_2170 = 0;
    (* src = "src/sdram.spade:207,20" *)
    logic[2:0] _e_2167;
    logic _e_2822;
    localparam[0:0] _e_2173 = 1;
    localparam[0:0] _e_2174 = 1;
    localparam[0:0] _e_2175 = 1;
    (* src = "src/sdram.spade:208,21" *)
    logic[2:0] _e_2172;
    (* src = "src/sdram.spade:201,26" *)
    logic[2:0] _e_2179;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_ras ;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_cas ;
    (* src = "src/sdram.spade:201,9" *)
    logic sp_we ;
    logic[12:0] sp_col13 ;
    (* src = "src/sdram.spade:212,36" *)
    logic[2:0] __n5;
    logic _e_2824;
    localparam[12:0] _e_2187 = 49;
    logic _e_2826;
    localparam[12:0] _e_2189 = 1024;
    logic _e_2828;
    logic _e_2830;
    logic _e_2832;
    localparam[0:0] _e_2833 = 1;
    localparam[12:0] _e_2197 = 0;
    (* src = "src/sdram.spade:212,30" *)
    logic[12:0] sp_out_addr ;
    localparam[12:0] _e_2205 = 0;
    (* src = "src/sdram.spade:224,15" *)
    logic[12:0] _e_2200;
    (* src = "src/sdram.spade:225,40" *)
    logic[1:0] _e_2211;
    (* src = "src/sdram.spade:225,13" *)
    logic[1:0] _e_2206;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3220;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3221;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3219;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2214;
    localparam[1:0] _e_2220 = 3;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2218;
    localparam[1:0] _e_2222 = 0;
    logic[1:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:285,34" *)
    logic[1:0] _e_3232;
    logic[1:0] _e_2225;
    (* src = "src/sdram.spade:228,48" *)
    logic[1:0] _e_2224;
    (* src = "src/sdram.spade:228,14" *)
    logic[1:0] _e_2217;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3238;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3239;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3237;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2228;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3248;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3247;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2227;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3256;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3257;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3255;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3254;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3266;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3265;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2231;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3274;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3275;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3273;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3272;
    (* src = "<compiler dir>/core/ops.spade:255,29" *)
    logic _e_3284;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3283;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_3282;
    localparam[0:0] _e_2239 = 0;
    localparam[0:0] _e_2240 = 1;
    (* src = "<compiler dir>/core/ops.spade:341,28" *)
    logic _e_3292;
    (* src = "<compiler dir>/core/ops.spade:341,36" *)
    logic _e_3293;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_3291;
    (* src = "<compiler dir>/core/ops.spade:341,9" *)
    logic _e_2243;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3302;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3303;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3301;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2241;
    (* src = "src/sdram.spade:223,5" *)
    logic[56:0] _e_2199;
    assign _e_2057 = sp_req_addr  >> _e_2059;
    assign sp_word  = _e_2057[24:0];
    assign sp_col  = sp_word [9:0];
    assign _e_2065 = sp_word  >> _e_2067;
    assign sp_row  = _e_2065[12:0];
    assign _e_2070 = sp_word  >> _e_2072;
    assign sp_bank  = _e_2070[1:0];
    assign _e_2078 = {3'd0};
    assign _e_2079 = {3'd0};
    assign _e_2077 = {_e_2078, _e_2079, _e_2080, _e_2081, _e_2082, _e_2083, _e_2084, _e_2085};
    (* src = "src/sdram.spade:181,10" *)
    
    sp_pocket_spade_sdram_step  sp_step_0 (.c_i(sp_c ), .bank_i(sp_bank ), .row_i(sp_row ), .req_valid_i(sp_req_valid ), .req_write_i(sp_req_write ), .output__(_e_2086));
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_c  <= _e_2077;
        end
        else begin
            sp_c  <= _e_2086;
        end
    end
    assign sp_anon  = sp_c [56:54];
    assign _e_2795 = sp_anon [2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2795, _e_2796})
            2'b1?: _e_2096 = sp_dq_in ;
            2'b01: _e_2096 = sp_rdata_r ;
            2'b?: _e_2096 = 16'dx;
        endcase
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_rdata_r  <= _e_2095;
        end
        else begin
            sp_rdata_r  <= _e_2096;
        end
    end
    assign __n1 = sp_c [56:54];
    assign _e_2798 = __n1[2:0] == 3'd4;
    always_comb begin
        priority casez ({_e_2798, _e_2799})
            2'b1?: _e_2107 = _e_2111;
            2'b01: _e_2107 = _e_2113;
            2'b?: _e_2107 = 1'dx;
        endcase
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_rvalid_r  <= _e_2106;
        end
        else begin
            sp_rvalid_r  <= _e_2107;
        end
    end
    assign __n2 = sp_c [56:54];
    assign _e_2801 = __n2[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2801, _e_2802})
            2'b1?: sp_issuing  = _e_2118;
            2'b01: sp_issuing  = _e_2120;
            2'b?: sp_issuing  = 1'dx;
        endcase
    end
    assign __n3 = sp_c [53:51];
    assign _e_2804 = __n3[2:0] == 3'd3;
    always_comb begin
        priority casez ({_e_2804, _e_2805})
            2'b1?: sp_is_wr  = _e_2126;
            2'b01: sp_is_wr  = _e_2128;
            2'b?: sp_is_wr  = 1'dx;
        endcase
    end
    assign __n4 = sp_c [53:51];
    assign _e_2807 = __n4[2:0] == 3'd2;
    always_comb begin
        priority casez ({_e_2807, _e_2808})
            2'b1?: sp_is_rd  = _e_2134;
            2'b01: sp_is_rd  = _e_2136;
            2'b?: sp_is_rd  = 1'dx;
        endcase
    end
    assign _e_2166 = sp_c [53:51];
    assign _e_2810 = _e_2166[2:0] == 3'd0;
    assign _e_2142 = {_e_2143, _e_2144, _e_2145};
    assign _e_2812 = _e_2166[2:0] == 3'd1;
    assign _e_2147 = {_e_2148, _e_2149, _e_2150};
    assign _e_2814 = _e_2166[2:0] == 3'd2;
    assign _e_2152 = {_e_2153, _e_2154, _e_2155};
    assign _e_2816 = _e_2166[2:0] == 3'd3;
    assign _e_2157 = {_e_2158, _e_2159, _e_2160};
    assign _e_2818 = _e_2166[2:0] == 3'd4;
    assign _e_2162 = {_e_2163, _e_2164, _e_2165};
    assign _e_2820 = _e_2166[2:0] == 3'd5;
    assign _e_2167 = {_e_2168, _e_2169, _e_2170};
    assign _e_2822 = _e_2166[2:0] == 3'd6;
    assign _e_2172 = {_e_2173, _e_2174, _e_2175};
    always_comb begin
        priority casez ({_e_2810, _e_2812, _e_2814, _e_2816, _e_2818, _e_2820, _e_2822})
            7'b1??????: _e_2179 = _e_2142;
            7'b01?????: _e_2179 = _e_2147;
            7'b001????: _e_2179 = _e_2152;
            7'b0001???: _e_2179 = _e_2157;
            7'b00001??: _e_2179 = _e_2162;
            7'b000001?: _e_2179 = _e_2167;
            7'b0000001: _e_2179 = _e_2172;
            7'b?: _e_2179 = 3'dx;
        endcase
    end
    assign sp_ras  = _e_2179[2];
    assign sp_cas  = _e_2179[1];
    assign sp_we  = _e_2179[0];
    assign sp_col13  = {3'b0, sp_col };
    assign __n5 = sp_c [53:51];
    assign _e_2824 = __n5[2:0] == 3'd6;
    assign _e_2826 = __n5[2:0] == 3'd4;
    assign _e_2828 = __n5[2:0] == 3'd1;
    assign _e_2830 = __n5[2:0] == 3'd2;
    assign _e_2832 = __n5[2:0] == 3'd3;
    always_comb begin
        priority casez ({_e_2824, _e_2826, _e_2828, _e_2830, _e_2832, _e_2833})
            6'b1?????: sp_out_addr  = _e_2187;
            6'b01????: sp_out_addr  = _e_2189;
            6'b001???: sp_out_addr  = sp_row ;
            6'b0001??: sp_out_addr  = sp_col13 ;
            6'b00001?: sp_out_addr  = sp_col13 ;
            6'b000001: sp_out_addr  = _e_2197;
            6'b?: sp_out_addr  = 13'dx;
        endcase
    end
    assign _e_2200 = sp_issuing  ? sp_out_addr  : _e_2205;
    assign _e_2211 = sp_c [30:29];
    assign _e_2206 = sp_issuing  ? sp_bank  : _e_2211;
    assign _e_3220 = {sp_issuing };
    assign _e_3221 = {sp_is_wr };
    assign _e_3219 = _e_3220 & _e_3221;
    assign _e_2214 = _e_3219;
    assign _e_2218 = sp_req_be  == _e_2220;
    assign sp_bits  = sp_req_be ;
    assign _e_3232 = ~sp_bits ;
    assign _e_2225 = _e_3232;
    assign _e_2224 = _e_2225[1:0];
    assign _e_2217 = _e_2218 ? _e_2222 : _e_2224;
    assign _e_3238 = {sp_issuing };
    assign _e_3239 = {sp_ras };
    assign _e_3237 = _e_3238 & _e_3239;
    assign _e_2228 = _e_3237;
    assign _e_3248 = {_e_2228};
    assign _e_3247 = ~_e_3248;
    assign _e_2227 = _e_3247;
    assign _e_3256 = {sp_issuing };
    assign _e_3257 = {sp_cas };
    assign _e_3255 = _e_3256 & _e_3257;
    assign _e_3254 = _e_3255;
    assign _e_3266 = {_e_3254};
    assign _e_3265 = ~_e_3266;
    assign _e_2231 = _e_3265;
    assign _e_3274 = {sp_issuing };
    assign _e_3275 = {sp_we };
    assign _e_3273 = _e_3274 & _e_3275;
    assign _e_3272 = _e_3273;
    assign _e_3284 = {_e_3272};
    assign _e_3283 = ~_e_3284;
    assign _e_3282 = _e_3283;
    assign _e_3292 = {sp_is_rd };
    assign _e_3293 = {sp_is_wr };
    assign _e_3291 = _e_3292 | _e_3293;
    assign _e_2243 = _e_3291;
    assign _e_3302 = {sp_issuing };
    assign _e_3303 = {_e_2243};
    assign _e_3301 = _e_3302 & _e_3303;
    assign _e_2241 = _e_3301;
    assign _e_2199 = {_e_2200, _e_2206, sp_req_wdata , _e_2214, _e_2217, _e_2227, _e_2231, _e_3282, _e_2239, _e_2240, _e_2241, sp_rdata_r , sp_rvalid_r };
    assign output__ = _e_2199;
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
    (* src = "src/main.spade:23,23" *)
    logic[7:0] sp_x8 ;
    (* src = "src/main.spade:24,23" *)
    logic[7:0] sp_y8 ;
    (* src = "src/main.spade:25,6" *)
    logic[7:0] _e_2256;
    (* src = "src/main.spade:25,23" *)
    logic[7:0] _e_2261;
    (* src = "src/main.spade:25,23" *)
    logic[7:0] _e_2260;
    (* src = "src/main.spade:25,5" *)
    logic[23:0] _e_2255;
    assign sp_x8  = sp_x [7:0];
    assign sp_y8  = sp_y [7:0];
    (* src = "src/main.spade:25,6" *)
    
    sp_core_ops_impl_76_wrapping_add_1627  sp_wrapping_add_0 (.self_i(sp_x8 ), .rhs_i(sp_frame ), .output__(_e_2256));
    (* src = "src/main.spade:25,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1627  sp_wrapping_add_1 (.self_i(sp_x8 ), .rhs_i(sp_y8 ), .output__(_e_2261));
    (* src = "src/main.spade:25,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1627  sp_wrapping_add_2 (.self_i(_e_2261), .rhs_i(sp_frame ), .output__(_e_2260));
    assign _e_2255 = {_e_2256, sp_y8 , _e_2260};
    assign output__ = _e_2255;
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
    localparam[9:0] _e_2269 = 0;
    localparam[9:0] _e_2273 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3310;
    localparam[9:0] _e_2275 = 0;
    localparam[9:0] _e_2280 = 1;
    (* src = "src/main.spade:31,73" *)
    logic[9:0] _e_2278;
    (* src = "src/main.spade:31,67" *)
    logic[9:0] _e_2277;
    (* src = "src/main.spade:31,42" *)
    logic[9:0] _e_2270;
    (* src = "src/main.spade:31,14" *)
    reg[9:0] sp_x ;
    localparam[9:0] _e_2284 = 0;
    localparam[9:0] _e_2288 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2286;
    localparam[9:0] _e_2293 = 511;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3314;
    localparam[9:0] _e_2295 = 0;
    localparam[9:0] _e_2300 = 1;
    (* src = "src/main.spade:33,40" *)
    logic[9:0] _e_2298;
    (* src = "src/main.spade:33,34" *)
    logic[9:0] _e_2297;
    (* src = "src/main.spade:33,9" *)
    logic[9:0] _e_2290;
    (* src = "src/main.spade:32,42" *)
    logic[9:0] _e_2285;
    (* src = "src/main.spade:32,14" *)
    reg[9:0] sp_y ;
    localparam[7:0] _e_2306 = 0;
    localparam[9:0] _e_2311 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2309;
    localparam[9:0] _e_2314 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2312;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3322;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3323;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3321;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3320;
    localparam[7:0] _e_2319 = 1;
    (* src = "src/main.spade:38,41" *)
    logic[7:0] _e_2317;
    (* src = "src/main.spade:38,35" *)
    logic[7:0] _e_2316;
    (* src = "src/main.spade:38,9" *)
    logic[7:0] _e_2307;
    (* src = "src/main.spade:37,14" *)
    reg[7:0] sp_frame ;
    localparam[9:0] _e_2327 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_2325;
    localparam[9:0] _e_2330 = 330;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_3332;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3336;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3337;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3335;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2324;
    localparam[9:0] _e_2333 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_3344;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3348;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3349;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3347;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2323;
    localparam[9:0] _e_2336 = 250;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_3356;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3360;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3361;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3359;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_visible ;
    localparam[9:0] _e_2344 = 10;
    (* src = "src/main.spade:43,15" *)
    logic[9:0] _e_2342;
    localparam[9:0] _e_2347 = 10;
    (* src = "src/main.spade:43,24" *)
    logic[9:0] _e_2345;
    (* src = "src/main.spade:43,9" *)
    logic[23:0] _e_2341;
    localparam[7:0] _e_2351 = 0;
    localparam[7:0] _e_2352 = 0;
    localparam[7:0] _e_2353 = 0;
    (* src = "src/main.spade:45,9" *)
    logic[23:0] _e_2350;
    (* src = "src/main.spade:42,21" *)
    logic[23:0] _e_2357;
    (* src = "src/main.spade:42,9" *)
    logic[7:0] sp_r ;
    (* src = "src/main.spade:42,9" *)
    logic[7:0] sp_g ;
    (* src = "src/main.spade:42,9" *)
    logic[7:0] sp_b ;
    localparam[7:0] _e_2361 = 0;
    (* src = "src/main.spade:50,14" *)
    reg[7:0] sp_r_out ;
    localparam[7:0] _e_2366 = 0;
    (* src = "src/main.spade:51,14" *)
    reg[7:0] sp_g_out ;
    localparam[7:0] _e_2371 = 0;
    (* src = "src/main.spade:52,14" *)
    reg[7:0] sp_b_out ;
    localparam[0:0] _e_2376 = 0;
    (* src = "src/main.spade:54,14" *)
    reg sp_de_out ;
    localparam[0:0] _e_2381 = 0;
    localparam[9:0] _e_2385 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2383;
    localparam[9:0] _e_2388 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_3370;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_3374;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_3375;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_3373;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2382;
    (* src = "src/main.spade:55,14" *)
    reg sp_vs_out ;
    localparam[0:0] _e_2392 = 0;
    localparam[9:0] _e_2395 = 3;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2393;
    (* src = "src/main.spade:56,14" *)
    reg sp_hs_out ;
    (* src = "src/main.spade:58,5" *)
    logic[26:0] _e_2396;
    assign _e_3310 = sp_x  == _e_2273;
    (* src = "src/main.spade:31,73" *)
    
    sp_core_ops_impl_76_wrapping_add_1629  sp_wrapping_add_0 (.self_i(sp_x ), .rhs_i(_e_2280), .output__(_e_2278));
    assign _e_2277 = _e_2278[9:0];
    assign _e_2270 = _e_3310 ? _e_2275 : _e_2277;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_x  <= _e_2269;
        end
        else begin
            sp_x  <= _e_2270;
        end
    end
    assign _e_2286 = sp_x  == _e_2288;
    assign _e_3314 = sp_y  == _e_2293;
    (* src = "src/main.spade:33,40" *)
    
    sp_core_ops_impl_76_wrapping_add_1629  sp_wrapping_add_1 (.self_i(sp_y ), .rhs_i(_e_2300), .output__(_e_2298));
    assign _e_2297 = _e_2298[9:0];
    assign _e_2290 = _e_3314 ? _e_2295 : _e_2297;
    assign _e_2285 = _e_2286 ? _e_2290 : sp_y ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_y  <= _e_2284;
        end
        else begin
            sp_y  <= _e_2285;
        end
    end
    assign _e_2309 = sp_x  == _e_2311;
    assign _e_2312 = sp_y  == _e_2314;
    assign _e_3322 = {_e_2309};
    assign _e_3323 = {_e_2312};
    assign _e_3321 = _e_3322 & _e_3323;
    assign _e_3320 = _e_3321;
    (* src = "src/main.spade:38,41" *)
    
    sp_core_ops_impl_76_wrapping_add_1627  sp_wrapping_add_2 (.self_i(sp_frame ), .rhs_i(_e_2319), .output__(_e_2317));
    assign _e_2316 = _e_2317[7:0];
    assign _e_2307 = _e_3320 ? _e_2316 : sp_frame ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_frame  <= _e_2306;
        end
        else begin
            sp_frame  <= _e_2307;
        end
    end
    assign _e_2325 = sp_x  >= _e_2327;
    assign _e_3332 = sp_x  < _e_2330;
    assign _e_3336 = {_e_2325};
    assign _e_3337 = {_e_3332};
    assign _e_3335 = _e_3336 & _e_3337;
    assign _e_2324 = _e_3335;
    assign _e_3344 = sp_y  >= _e_2333;
    assign _e_3348 = {_e_2324};
    assign _e_3349 = {_e_3344};
    assign _e_3347 = _e_3348 & _e_3349;
    assign _e_2323 = _e_3347;
    assign _e_3356 = sp_y  < _e_2336;
    assign _e_3360 = {_e_2323};
    assign _e_3361 = {_e_3356};
    assign _e_3359 = _e_3360 & _e_3361;
    assign sp_visible  = _e_3359;
    (* src = "src/main.spade:43,15" *)
    
    sp_core_ops_impl_78_wrapping_sub_1638  sp_wrapping_sub_0 (.self_i(sp_x ), .rhs_i(_e_2344), .output__(_e_2342));
    (* src = "src/main.spade:43,24" *)
    
    sp_core_ops_impl_78_wrapping_sub_1638  sp_wrapping_sub_1 (.self_i(sp_y ), .rhs_i(_e_2347), .output__(_e_2345));
    (* src = "src/main.spade:43,9" *)
    
    sp_pocket_spade_pixel  sp_pixel_0 (.x_i(_e_2342), .y_i(_e_2345), .frame_i(sp_frame ), .output__(_e_2341));
    assign _e_2350 = {_e_2351, _e_2352, _e_2353};
    assign _e_2357 = sp_visible  ? _e_2341 : _e_2350;
    assign sp_r  = _e_2357[23:16];
    assign sp_g  = _e_2357[15:8];
    assign sp_b  = _e_2357[7:0];
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_r_out  <= _e_2361;
        end
        else begin
            sp_r_out  <= sp_r ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_g_out  <= _e_2366;
        end
        else begin
            sp_g_out  <= sp_g ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_b_out  <= _e_2371;
        end
        else begin
            sp_b_out  <= sp_b ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_de_out  <= _e_2376;
        end
        else begin
            sp_de_out  <= sp_visible ;
        end
    end
    assign _e_2383 = sp_x  == _e_2385;
    assign _e_3370 = sp_y  == _e_2388;
    assign _e_3374 = {_e_2383};
    assign _e_3375 = {_e_3370};
    assign _e_3373 = _e_3374 & _e_3375;
    assign _e_2382 = _e_3373;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_vs_out  <= _e_2381;
        end
        else begin
            sp_vs_out  <= _e_2382;
        end
    end
    assign _e_2393 = sp_x  == _e_2395;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_hs_out  <= _e_2392;
        end
        else begin
            sp_hs_out  <= _e_2393;
        end
    end
    assign _e_2396 = {sp_r_out , sp_g_out , sp_b_out , sp_de_out , sp_vs_out , sp_hs_out };
    assign output__ = _e_2396;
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


module sp_core_ops_impl_76_wrapping_add_1627  (
        input[7:0] self_i,
        input[7:0] rhs_i,
        output[7:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1627] )
    logic[7:0] sp_self ;
    assign sp_self  = self_i;
    logic[7:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[8:0] _e_2543;
    logic[8:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[7:0] _e_2548;
    logic[7:0] _e_2547;
    assign _e_2543 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2543;
    assign _e_2548 = sp_bits [7-:8];
    assign _e_2547 = _e_2548;
    assign output__ = _e_2547;
endmodule


module sp_core_ops_impl_76_wrapping_add_1629  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1629] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[10:0] _e_2543;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[9:0] _e_2548;
    logic[9:0] _e_2547;
    assign _e_2543 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2543;
    assign _e_2548 = sp_bits [9-:10];
    assign _e_2547 = _e_2548;
    assign output__ = _e_2547;
endmodule


module sp_core_ops_impl_78_wrapping_sub_1638  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#78::wrapping_sub[1638] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:188,62" *)
    logic[10:0] _e_2565;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:189,34" *)
    logic[9:0] _e_2570;
    logic[9:0] _e_2569;
    assign _e_2565 = sp_self  - sp_rhs ;
    assign sp_bits  = _e_2565;
    assign _e_2570 = sp_bits [9-:10];
    assign _e_2569 = _e_2570;
    assign output__ = _e_2569;
endmodule

`default_nettype none