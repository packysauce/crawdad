`timescale 1ns/1ps
`include "trace.vh"

module tb_pmp_match;
    `include "trace.vh"
    `include "../build/generated/bench/kernel_memory.vh"

    reg [127:0] configs = 0;
    reg [511:0] addresses = 0;
    reg [4:0] count = 0;
    reg machine = 0;
    reg [1:0] access = 0;
    reg [31:0] address = 0;
    reg [2:0] size = 0;
    wire [2:0] got;

    matcher dut (
        .configs_i(configs),
        .addresses_i(addresses),
        .count_i(count),
        .machine_i(machine),
        .access_i(access),
        .address_i(address),
        .size_i(size),
        .output__(got)
    );

    string line;
    string case_id;
    string operation;
    string privilege;
    string access_name;
    string expected;
    string new_case_id;
    string new_operation;
    string new_privilege;
    string new_access_name;
    string new_expected;
    string entry_id;
    string address_text;
    string value_text;
    string entry_config_text;
    string entry_address_text;
    integer pa_bits;
    integer grain;
    integer entry_count;
    integer access_size;
    integer new_pa_bits;
    integer new_grain;
    integer new_entry_count;
    integer new_access_size;
    integer new_entry_index;
    integer entry_index;
    integer parsed;
    integer fd;
    integer total;
    integer supported;
    integer skipped;
    reg [63:0] case_address;
    reg [31:0] entry_cfg;
    reg [31:0] entry_address;
    reg have_case;
    reg entries_valid;
    reg [2:0] expected_code;
    function automatic [63:0] parse_hex(input string text);
        integer i;
        integer first;
        reg [3:0] digit;
        reg [63:0] result;
        begin
            result = 0;
            first = (text.len() >= 2 && text.getc(0) == 8'h30 && text.getc(1) == 8'h78) ? 2 : 0;
            for (i = first; i < text.len(); i = i + 1) begin
                case (text.getc(i))
                    8'h30: digit = 0;
                    8'h31: digit = 1;
                    8'h32: digit = 2;
                    8'h33: digit = 3;
                    8'h34: digit = 4;
                    8'h35: digit = 5;
                    8'h36: digit = 6;
                    8'h37: digit = 7;
                    8'h38: digit = 8;
                    8'h39: digit = 9;
                    8'h61, 8'h41: digit = 10;
                    8'h62, 8'h42: digit = 11;
                    8'h63, 8'h43: digit = 12;
                    8'h64, 8'h44: digit = 13;
                    8'h65, 8'h45: digit = 14;
                    8'h66, 8'h46: digit = 15;
                    default: digit = 0;
                endcase
                result = (result << 4) | digit;
            end
            parse_hex = result;
        end
    endfunction

    task run_case;
        begin
            if (operation == "access"
                && grain == 0
                && pa_bits >= 32
                && entry_count <= 16
                && case_address <= 64'hffff_ffff
                && case_address + access_size <= 64'h1_0000_0000
                && entries_valid) begin
                if (expected == "allow")
                    expected_code = 0;
                else if (expected == "deny_no_match")
                    expected_code = 1;
                else if (expected == "deny_partial")
                    expected_code = 2;
                else if (expected == "deny_rights")
                    expected_code = 3;
                else if (expected == "unknown_reserved")
                    expected_code = 4;
                else
                    $fatal(1, "%0s: unknown fixture expectation %0s", case_id, expected);

                machine = privilege == "M";
                if (access_name == "R")
                    access = 0;
                else if (access_name == "W")
                    access = 1;
                else if (access_name == "X")
                    access = 2;
                else
                    $fatal(1, "%0s: unknown access type %0s", case_id, access_name);
                address = case_address[31:0];
                size = access_size;
                count = entry_count;
                #1;
                if (got !== expected_code)
                    $display("PMP fixture mismatch: %0s", case_id);
                trace_case("case", address, size, got, expected_code);
                supported = supported + 1;
            end else begin
                skipped = skipped + 1;
            end
            total = total + 1;
        end
    endtask

    initial begin
        trace_begin("pmp_match");
        total = 0;
        supported = 0;
        skipped = 0;
        have_case = 0;
        fd = $fopen("pmp_cases.txt", "r");
        if (fd == 0)
            $fatal(1, "cannot open shared PMP fixtures");

        while (!$feof(fd)) begin
            if ($fgets(line, fd) != 0) begin
                parsed = $sscanf(
                    line,
                    "case %s %s %d %d %s %s %s %d %d %d %s %s",
                    new_case_id, new_operation, new_pa_bits, new_grain, new_privilege, new_access_name,
                    address_text, new_access_size, new_entry_count, new_entry_index, value_text, new_expected
                );
                if (parsed == 12) begin
                    if (have_case)
                        run_case();
                    case_id = new_case_id;
                    operation = new_operation;
                    pa_bits = new_pa_bits;
                    grain = new_grain;
                    privilege = new_privilege;
                    access_name = new_access_name;
                    expected = new_expected;
                    case_address = parse_hex(address_text);
                    access_size = new_access_size;
                    entry_count = new_entry_count;
                    configs = 0;
                    addresses = 0;
                    entries_valid = 1;
                    have_case = 1;
                end else begin
                    parsed = $sscanf(line, "entry %s %d %s %s",
                                     entry_id, entry_index, entry_config_text, entry_address_text);
                    if (parsed == 4 && have_case) begin
                        if (entry_id != case_id)
                            $fatal(1, "%0s: entry belongs to %0s", case_id, entry_id);
                        if (entry_index < 0 || entry_index >= entry_count)
                            $fatal(1, "%0s: entry index %0d out of range", case_id, entry_index);
                        if (entry_index >= 16) begin
                            entries_valid = 0;
                        end else begin
                            entry_cfg = parse_hex(entry_config_text);
                            entry_address = parse_hex(entry_address_text);
                            if (entry_address > 32'h3fff_ffff)
                                entries_valid = 0;
                            configs[entry_index*8 +: 8] = entry_cfg[7:0];
                            addresses[entry_index*32 +: 32] = entry_address;
                        end
                    end
                end
            end
        end
        if (have_case)
            run_case();
        $fclose(fd);
        configs = 0;
        addresses = 0;
        configs[7:0] = KERNEL_CODE_CFG;
        configs[15:8] = KERNEL_DATA_CFG;
        addresses[31:0] = KERNEL_CODE_PMPADDR;
        addresses[63:32] = KERNEL_DATA_PMPADDR;
        count = 16;
        machine = 1;
        size = 4;
        address = KERNEL_CODE_BASE;
        access = 2; #1; trace_case("code fetch", address, size, got, 0);
        access = 1; #1; trace_case("code store", address, size, got, 3);
        address = KERNEL_CODE_BASE + KERNEL_CODE_SIZE - 4;
        access = 2; #1; trace_case("code top", address, size, got, 0);
        access = 1; #1; trace_case("code top store", address, size, got, 3);
        address = KERNEL_DATA_BASE;
        access = 1; #1; trace_case("data store", address, size, got, 0);
        access = 2; #1; trace_case("data fetch", address, size, got, 3);
        address = KERNEL_DATA_BASE + KERNEL_DATA_SIZE - 4;
        access = 1; #1; trace_case("stack store", address, size, got, 0);
        access = 2; #1; trace_case("stack fetch", address, size, got, 3);
        trace_case("supported", supported, skipped, supported != 0, 1);
        trace_end("Spade PMP matcher agrees with its supported shared spec fixtures");
        $finish;
    end
endmodule
