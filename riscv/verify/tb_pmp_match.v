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
    wire [2:0] fetch_got;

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

    // The core's fetch check: `hits` alone, because a four-aligned word cannot straddle a
    // four-aligned region end. It must give the same answer as the full check for every
    // four-byte, four-aligned access — which is exactly the case a fetch is.
    wire [32:0] fetch_start = {1'b0, address};
    fetch_matcher fetch_dut (
        .configs_i(configs),
        .addresses_i(addresses),
        .count_i(count),
        .start_i(fetch_start),
        .output__(fetch_got)
    );

    integer fetch_checked = 0;
    integer fetch_disagreed = 0;
    integer fetch_n;
    integer fetch_i;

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


    // The shared fixtures pin the matcher to the cases the spec names. This pins it to the
    // *previous implementation* on the cases the spec does not name: a transcription of the
    // algorithm as it stood, swept against the DUT. It is what makes a rewrite of the compare
    // tree checkable — the fixtures alone would pass a matcher that only got their edges right.
    reg [32:0] ref_start;
    reg [32:0] ref_end;
    reg [32:0] ref_limit = 33'h1_0000_0000;
    integer sweep_n;
    integer sweep_i;
    integer mismatches;
    reg [31:0] base;
    reg [7:0] cfg;
    reg [2:0] ref_code;
    reg contract;
    integer compared;

    task automatic reference(
        input [127:0] cfg_in,
        input [511:0] addr_in,
        input [4:0] cnt,
        input mach,
        input [1:0] acc,
        input [31:0] a,
        input [2:0] sz,
        output [2:0] code
    );
        integer i;
        reg [1:0] mode;
        reg [31:0] prev;
        reg [31:0] napot_ones;
        reg [31:0] napot_base;
        reg [32:0] prev_ext;
        reg [32:0] addr_ext;
        reg [32:0] tor_start;
        reg [32:0] tor_end;
        reg [32:0] na4_start;
        reg [32:0] na4_end;
        reg [32:0] napot_start;
        reg [32:0] napot_size;
        reg [32:0] napot_end;
        reg [32:0] start33;
        reg [32:0] end33;
        reg active;
        reg hit;
        reg whole;
        reg permission;
        reg [7:0] cfg;
        begin
            start33 = {1'b0, a};
            end33 = start33 + {30'd0, sz};
            code = 3'd0;
            hit = 1'b0;
            for (i = 0; i < 16; i = i + 1) begin
                cfg = cfg_in[i*8 +: 8];
                prev = (i == 0) ? 32'd0 : addr_in[(i-1)*32 +: 32];
                mode = (cfg >> 3) & 2'd3;
                prev_ext = {1'b0, prev};
                addr_ext = {1'b0, addr_in[i*32 +: 32]};
                tor_start = (i == 0) ? 33'd0 : (prev_ext << 2);
                tor_end = addr_ext << 2;
                na4_start = tor_end;
                na4_end = na4_start + 33'd4;
                napot_ones = (addr_ext[31:0] ^ (addr_ext[31:0] + 32'd1)) >> 1;
                napot_base = addr_ext[31:0] & ~napot_ones;
                napot_start = {1'b0, napot_base} << 2;
                napot_size = ({1'b0, napot_ones} + 33'd1) << 3;
                napot_end = (napot_ones >= 32'h1fff_ffff) ? ref_limit : napot_start + napot_size;
                case (mode)
                    2'd0: begin active = 1'b0; ref_start = napot_start; ref_end = napot_end; end
                    2'd1: begin active = tor_start < tor_end; ref_start = tor_start; ref_end = tor_end; end
                    2'd2: begin active = 1'b1; ref_start = na4_start; ref_end = na4_end; end
                    default: begin
                        active = napot_start < ref_limit;
                        ref_start = napot_start;
                        ref_end = napot_end;
                    end
                endcase
                if (!hit && i < cnt && active && start33 < ref_end && ref_start < end33) begin
                    hit = 1'b1;
                    whole = start33 >= ref_start && end33 <= ref_end;
                    permission = (acc == 2'd0) ? cfg[0] :
                                 (acc == 2'd1) ? cfg[1] : cfg[2];
                    if (!whole)
                        code = 3'd2;
                    else if (mach && cfg[7] == 1'b0)
                        code = 3'd0;
                    else if (cfg[1:0] == 2'd2)
                        code = 3'd4;
                    else if (permission)
                        code = 3'd0;
                    else
                        code = 3'd3;
                end
            end
            if (sz == 0 || end33 > ref_limit)
                code = 3'd2;
            else if (!hit)
                code = (cnt == 0 || mach) ? 3'd0 : 3'd1;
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

        // Differential sweep. Random regions biased towards plausible ones — 4-byte aligned
        // bases, nearby bounds — because uniformly random 32-bit words almost never overlap and
        // would only ever exercise the no-match arm.
        mismatches = 0;
        compared = 0;
        fetch_checked = 0;
        fetch_disagreed = 0;
        for (sweep_n = 0; sweep_n < 40000; sweep_n = sweep_n + 1) begin
            base = {$urandom} & 32'h0000_fff0;
            for (sweep_i = 0; sweep_i < 16; sweep_i = sweep_i + 1) begin
                cfg = 8'($urandom);
                cfg[4:3] = $urandom_range(0, 3);
                configs[sweep_i*8 +: 8] = cfg;
                if ($urandom_range(0, 3) == 0)
                    addresses[sweep_i*32 +: 32] = {$urandom};
                else
                    addresses[sweep_i*32 +: 32] = base + ($urandom_range(0, 16) << 2);
            end
            count = $urandom_range(0, 16);
            machine = $urandom_range(0, 1);
            access = $urandom_range(0, 2);
            case ($urandom_range(0, 3))
                0: access = 2'd3;
                default: access = access;
            endcase
            case ($urandom_range(0, 5))
                0: size = 3'd0;
                1: size = 3'd1;
                2: size = 3'd2;
                3: size = 3'd3;
                4: size = 3'd4;
                default: size = 3'd7;
            endcase
            if ($urandom_range(0, 7) == 0)
                address = {$urandom};
            else
                address = base + $urandom_range(0, 72);
            reference(configs, addresses, count, machine, access, address, size, ref_code);
            #1;
            // The contract this matcher answers for is a legal access — one, two or four bytes —
            // that stays inside its four-byte granule. On that domain it must agree with the
            // previous implementation exactly. Off it, the only thing promised is that nothing
            // is allowed: a size no instruction produces, or an access straddling a granule, is
            // "partial" rather than "allow".
            contract = (size == 3'd1 || size == 3'd2 || size == 3'd4);
            if (contract) begin
                compared = compared + 1;
                if (got !== ref_code) begin
                    mismatches = mismatches + 1;
                    if (mismatches <= 5)
                        $display("sweep mismatch: %08x size=%0d count=%0d mach=%0d acc=%0d got=%0d ref=%0d cfg=%032x addr=%0128x",
                                 address, size, count, machine, access, got, ref_code, configs, addresses);
                end
            end else if (got !== 3'd2) begin
                // A size no instruction produces is answered "partial", never guessed at. The
                // previous implementation computed a range for it out of whatever the three bits
                // happened to say; this one declines.
                mismatches = mismatches + 1;
                if (mismatches <= 5)
                    $display("sweep guessed at an out-of-contract size: %08x size=%0d count=%0d mach=%0d acc=%0d got=%0d",
                             address, size, count, machine, access, got);
            end
        end
        trace_case("differential sweep", compared, 40000 - compared, mismatches, 0);

        // The core's fetch check is `hits` alone, and that is the whole answer only because a
        // four-byte access at a four-aligned start cannot straddle a four-aligned region end.
        // So: every such access, against every entry the randomiser can build, in the mode the
        // core is in (machine, execute) must answer exactly what the full check answers.
        // The first version of this compared against the sweep's random machine and access bits
        // and found 719 "disagreements" — all of them the sweep asking a question a fetch never
        // asks.
        fetch_checked = 0;
        fetch_disagreed = 0;
        for (fetch_n = 0; fetch_n < 5000; fetch_n = fetch_n + 1) begin
            base = {$urandom} & 32'h0000_fff0;
            for (fetch_i = 0; fetch_i < 16; fetch_i = fetch_i + 1) begin
                cfg = 8'($urandom);
                cfg[4:3] = $urandom_range(0, 3);
                configs[fetch_i*8 +: 8] = cfg;
                if ($urandom_range(0, 3) == 0)
                    addresses[fetch_i*32 +: 32] = {$urandom};
                else
                    addresses[fetch_i*32 +: 32] = base + ($urandom_range(0, 16) << 2);
            end
            count = $urandom_range(0, 16);
            machine = 1;
            access = 2;
            size = 3'd4;
            address = base + ($urandom_range(0, 17) << 2);
            #1;
            fetch_checked = fetch_checked + 1;
            if (fetch_got !== got) begin
                fetch_disagreed = fetch_disagreed + 1;
                if (fetch_disagreed <= 5)
                    $display("fetch check disagrees: %08x count=%0d fetch=%0d check=%0d cfg=%032x addr=%0128x",
                             address, count, fetch_got, got, configs, addresses);
            end
        end
        trace_case("fetch vs full check", fetch_checked, 5000 - fetch_checked, fetch_disagreed, 0);
        if (fetch_disagreed != 0)
            $fatal(1, "%0d four-aligned words answered differently by the fetch check", fetch_disagreed);

        if (mismatches != 0)
            $fatal(1, "%0d swept cases disagree with the reference", mismatches);
        if (compared < 5000)
            $fatal(1, "only %0d of 40000 swept cases landed on the contract", compared);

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
