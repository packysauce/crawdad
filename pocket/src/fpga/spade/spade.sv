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


module sp_std_cdc_sync2_1538  (
        input clk_i,
        input input_i,
        output output__
    );
    `COCOTB_CODE( std::cdc::sync2[1538] )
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
    
    sp_std_cdc_sync2_1538  sp_sync2_0 (.clk_i(sp_clk ), .input_i(sp_input ), .output__(_e_542));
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
    logic _e_2342;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2341;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_1068;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2350;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2351;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2349;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2348;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_2342 = {sp_old_value };
    assign _e_2341 = ~_e_2342;
    assign _e_1068 = _e_2341;
    assign _e_2350 = {sp_value };
    assign _e_2351 = {_e_1068};
    assign _e_2349 = _e_2350 & _e_2351;
    assign _e_2348 = _e_2349;
    assign output__ = _e_2348;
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
    logic _e_2360;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2359;
    (* src = "<compiler dir>/core/ops.spade:255,9" *)
    logic _e_2358;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2368;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2369;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2367;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1074;
    always @(posedge sp_clk ) begin
        sp_old_value  <= sp_value ;
    end
    assign _e_2360 = {sp_value };
    assign _e_2359 = ~_e_2360;
    assign _e_2358 = _e_2359;
    assign _e_2368 = {_e_2358};
    assign _e_2369 = {sp_old_value };
    assign _e_2367 = _e_2368 & _e_2369;
    assign _e_1074 = _e_2367;
    assign output__ = _e_1074;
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
    (* src = "src/main.spade:21,23" *)
    logic[7:0] sp_x8 ;
    (* src = "src/main.spade:22,23" *)
    logic[7:0] sp_y8 ;
    (* src = "src/main.spade:23,6" *)
    logic[7:0] _e_1761;
    (* src = "src/main.spade:23,23" *)
    logic[7:0] _e_1766;
    (* src = "src/main.spade:23,23" *)
    logic[7:0] _e_1765;
    (* src = "src/main.spade:23,5" *)
    logic[23:0] _e_1760;
    assign sp_x8  = sp_x [7:0];
    assign sp_y8  = sp_y [7:0];
    (* src = "src/main.spade:23,6" *)
    
    sp_core_ops_impl_76_wrapping_add_1539  sp_wrapping_add_0 (.self_i(sp_x8 ), .rhs_i(sp_frame ), .output__(_e_1761));
    (* src = "src/main.spade:23,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1539  sp_wrapping_add_1 (.self_i(sp_x8 ), .rhs_i(sp_y8 ), .output__(_e_1766));
    (* src = "src/main.spade:23,23" *)
    
    sp_core_ops_impl_76_wrapping_add_1539  sp_wrapping_add_2 (.self_i(_e_1766), .rhs_i(sp_frame ), .output__(_e_1765));
    assign _e_1760 = {_e_1761, sp_y8 , _e_1765};
    assign output__ = _e_1760;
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
    localparam[9:0] _e_1774 = 0;
    localparam[9:0] _e_1778 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2376;
    localparam[9:0] _e_1780 = 0;
    localparam[9:0] _e_1785 = 1;
    (* src = "src/main.spade:29,73" *)
    logic[9:0] _e_1783;
    (* src = "src/main.spade:29,67" *)
    logic[9:0] _e_1782;
    (* src = "src/main.spade:29,42" *)
    logic[9:0] _e_1775;
    (* src = "src/main.spade:29,14" *)
    reg[9:0] sp_x ;
    localparam[9:0] _e_1789 = 0;
    localparam[9:0] _e_1793 = 399;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1791;
    localparam[9:0] _e_1798 = 511;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1796;
    localparam[9:0] _e_1800 = 0;
    localparam[9:0] _e_1805 = 1;
    (* src = "src/main.spade:31,40" *)
    logic[9:0] _e_1803;
    (* src = "src/main.spade:31,34" *)
    logic[9:0] _e_1802;
    (* src = "src/main.spade:31,9" *)
    logic[9:0] _e_1795;
    (* src = "src/main.spade:30,42" *)
    logic[9:0] _e_1790;
    (* src = "src/main.spade:30,14" *)
    reg[9:0] sp_y ;
    localparam[7:0] _e_1811 = 0;
    localparam[9:0] _e_1816 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_2382;
    localparam[9:0] _e_1819 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1817;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2388;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2389;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2387;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1813;
    localparam[7:0] _e_1824 = 1;
    (* src = "src/main.spade:36,41" *)
    logic[7:0] _e_1822;
    (* src = "src/main.spade:36,35" *)
    logic[7:0] _e_1821;
    (* src = "src/main.spade:36,9" *)
    logic[7:0] _e_1812;
    (* src = "src/main.spade:35,14" *)
    reg[7:0] sp_frame ;
    localparam[9:0] _e_1832 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_1830;
    localparam[9:0] _e_1835 = 330;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_2398;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2402;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2403;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2401;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1829;
    localparam[9:0] _e_1838 = 10;
    (* src = "<compiler dir>/core/ops.spade:469,9" *)
    logic _e_1836;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2414;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2415;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2413;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1828;
    localparam[9:0] _e_1841 = 250;
    (* src = "<compiler dir>/core/ops.spade:454,9" *)
    logic _e_1839;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2426;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2427;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2425;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic sp_visible ;
    localparam[9:0] _e_1849 = 10;
    (* src = "src/main.spade:41,15" *)
    logic[9:0] _e_1847;
    localparam[9:0] _e_1852 = 10;
    (* src = "src/main.spade:41,24" *)
    logic[9:0] _e_1850;
    (* src = "src/main.spade:41,9" *)
    logic[23:0] _e_1846;
    localparam[7:0] _e_1856 = 0;
    localparam[7:0] _e_1857 = 0;
    localparam[7:0] _e_1858 = 0;
    (* src = "src/main.spade:43,9" *)
    logic[23:0] _e_1855;
    (* src = "src/main.spade:40,21" *)
    logic[23:0] _e_1843;
    (* src = "src/main.spade:40,9" *)
    logic[7:0] sp_r ;
    (* src = "src/main.spade:40,9" *)
    logic[7:0] sp_g ;
    (* src = "src/main.spade:40,9" *)
    logic[7:0] sp_b ;
    localparam[7:0] _e_1866 = 0;
    (* src = "src/main.spade:48,14" *)
    reg[7:0] sp_r_out ;
    localparam[7:0] _e_1871 = 0;
    (* src = "src/main.spade:49,14" *)
    reg[7:0] sp_g_out ;
    localparam[7:0] _e_1876 = 0;
    (* src = "src/main.spade:50,14" *)
    reg[7:0] sp_b_out ;
    localparam[0:0] _e_1881 = 0;
    (* src = "src/main.spade:52,14" *)
    reg sp_de_out ;
    localparam[0:0] _e_1886 = 0;
    localparam[9:0] _e_1890 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1888;
    localparam[9:0] _e_1893 = 0;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1891;
    (* src = "<compiler dir>/core/ops.spade:297,29" *)
    logic _e_2440;
    (* src = "<compiler dir>/core/ops.spade:297,37" *)
    logic _e_2441;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_2439;
    (* src = "<compiler dir>/core/ops.spade:297,9" *)
    logic _e_1887;
    (* src = "src/main.spade:53,14" *)
    reg sp_vs_out ;
    localparam[0:0] _e_1897 = 0;
    localparam[9:0] _e_1900 = 3;
    (* src = "<compiler dir>/core/ops.spade:53,9" *)
    logic _e_1898;
    (* src = "src/main.spade:54,14" *)
    reg sp_hs_out ;
    (* src = "src/main.spade:56,5" *)
    logic[26:0] _e_1901;
    assign _e_2376 = sp_x  == _e_1778;
    (* src = "src/main.spade:29,73" *)
    
    sp_core_ops_impl_76_wrapping_add_1541  sp_wrapping_add_0 (.self_i(sp_x ), .rhs_i(_e_1785), .output__(_e_1783));
    assign _e_1782 = _e_1783[9:0];
    assign _e_1775 = _e_2376 ? _e_1780 : _e_1782;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_x  <= _e_1774;
        end
        else begin
            sp_x  <= _e_1775;
        end
    end
    assign _e_1791 = sp_x  == _e_1793;
    assign _e_1796 = sp_y  == _e_1798;
    (* src = "src/main.spade:31,40" *)
    
    sp_core_ops_impl_76_wrapping_add_1541  sp_wrapping_add_1 (.self_i(sp_y ), .rhs_i(_e_1805), .output__(_e_1803));
    assign _e_1802 = _e_1803[9:0];
    assign _e_1795 = _e_1796 ? _e_1800 : _e_1802;
    assign _e_1790 = _e_1791 ? _e_1795 : sp_y ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_y  <= _e_1789;
        end
        else begin
            sp_y  <= _e_1790;
        end
    end
    assign _e_2382 = sp_x  == _e_1816;
    assign _e_1817 = sp_y  == _e_1819;
    assign _e_2388 = {_e_2382};
    assign _e_2389 = {_e_1817};
    assign _e_2387 = _e_2388 & _e_2389;
    assign _e_1813 = _e_2387;
    (* src = "src/main.spade:36,41" *)
    
    sp_core_ops_impl_76_wrapping_add_1539  sp_wrapping_add_2 (.self_i(sp_frame ), .rhs_i(_e_1824), .output__(_e_1822));
    assign _e_1821 = _e_1822[7:0];
    assign _e_1812 = _e_1813 ? _e_1821 : sp_frame ;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_frame  <= _e_1811;
        end
        else begin
            sp_frame  <= _e_1812;
        end
    end
    assign _e_1830 = sp_x  >= _e_1832;
    assign _e_2398 = sp_x  < _e_1835;
    assign _e_2402 = {_e_1830};
    assign _e_2403 = {_e_2398};
    assign _e_2401 = _e_2402 & _e_2403;
    assign _e_1829 = _e_2401;
    assign _e_1836 = sp_y  >= _e_1838;
    assign _e_2414 = {_e_1829};
    assign _e_2415 = {_e_1836};
    assign _e_2413 = _e_2414 & _e_2415;
    assign _e_1828 = _e_2413;
    assign _e_1839 = sp_y  < _e_1841;
    assign _e_2426 = {_e_1828};
    assign _e_2427 = {_e_1839};
    assign _e_2425 = _e_2426 & _e_2427;
    assign sp_visible  = _e_2425;
    (* src = "src/main.spade:41,15" *)
    
    sp_core_ops_impl_78_wrapping_sub_1544  sp_wrapping_sub_0 (.self_i(sp_x ), .rhs_i(_e_1849), .output__(_e_1847));
    (* src = "src/main.spade:41,24" *)
    
    sp_core_ops_impl_78_wrapping_sub_1544  sp_wrapping_sub_1 (.self_i(sp_y ), .rhs_i(_e_1852), .output__(_e_1850));
    (* src = "src/main.spade:41,9" *)
    
    sp_pocket_spade_pixel  sp_pixel_0 (.x_i(_e_1847), .y_i(_e_1850), .frame_i(sp_frame ), .output__(_e_1846));
    assign _e_1855 = {_e_1856, _e_1857, _e_1858};
    assign _e_1843 = sp_visible  ? _e_1846 : _e_1855;
    assign sp_r  = _e_1843[23:16];
    assign sp_g  = _e_1843[15:8];
    assign sp_b  = _e_1843[7:0];
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_r_out  <= _e_1866;
        end
        else begin
            sp_r_out  <= sp_r ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_g_out  <= _e_1871;
        end
        else begin
            sp_g_out  <= sp_g ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_b_out  <= _e_1876;
        end
        else begin
            sp_b_out  <= sp_b ;
        end
    end
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_de_out  <= _e_1881;
        end
        else begin
            sp_de_out  <= sp_visible ;
        end
    end
    assign _e_1888 = sp_x  == _e_1890;
    assign _e_1891 = sp_y  == _e_1893;
    assign _e_2440 = {_e_1888};
    assign _e_2441 = {_e_1891};
    assign _e_2439 = _e_2440 & _e_2441;
    assign _e_1887 = _e_2439;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_vs_out  <= _e_1886;
        end
        else begin
            sp_vs_out  <= _e_1887;
        end
    end
    assign _e_1898 = sp_x  == _e_1900;
    always @(posedge sp_clk ) begin
        if (sp_rst ) begin
            sp_hs_out  <= _e_1897;
        end
        else begin
            sp_hs_out  <= _e_1898;
        end
    end
    assign _e_1901 = {sp_r_out , sp_g_out , sp_b_out , sp_de_out , sp_vs_out , sp_hs_out };
    assign output__ = _e_1901;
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


module sp_core_ops_impl_76_wrapping_add_1539  (
        input[7:0] self_i,
        input[7:0] rhs_i,
        output[7:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1539] )
    logic[7:0] sp_self ;
    assign sp_self  = self_i;
    logic[7:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[8:0] _e_2048;
    logic[8:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[7:0] _e_2053;
    logic[7:0] _e_2052;
    assign _e_2048 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2048;
    assign _e_2053 = sp_bits [7-:8];
    assign _e_2052 = _e_2053;
    assign output__ = _e_2052;
endmodule


module sp_core_ops_impl_76_wrapping_add_1541  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#76::wrapping_add[1541] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:166,62" *)
    logic[10:0] _e_2048;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:167,34" *)
    logic[9:0] _e_2053;
    logic[9:0] _e_2052;
    assign _e_2048 = sp_self  + sp_rhs ;
    assign sp_bits  = _e_2048;
    assign _e_2053 = sp_bits [9-:10];
    assign _e_2052 = _e_2053;
    assign output__ = _e_2052;
endmodule


module sp_core_ops_impl_78_wrapping_sub_1544  (
        input[9:0] self_i,
        input[9:0] rhs_i,
        output[9:0] output__
    );
    `COCOTB_CODE( core::ops::impl#78::wrapping_sub[1544] )
    logic[9:0] sp_self ;
    assign sp_self  = self_i;
    logic[9:0] sp_rhs ;
    assign sp_rhs  = rhs_i;
    (* src = "<compiler dir>/core/ops.spade:188,62" *)
    logic[10:0] _e_2070;
    logic[10:0] sp_bits ;
    (* src = "<compiler dir>/core/ops.spade:189,34" *)
    logic[9:0] _e_2075;
    logic[9:0] _e_2074;
    assign _e_2070 = sp_self  - sp_rhs ;
    assign sp_bits  = _e_2070;
    assign _e_2075 = sp_bits [9-:10];
    assign _e_2074 = _e_2075;
    assign output__ = _e_2074;
endmodule

`default_nettype none