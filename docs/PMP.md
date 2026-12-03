# PMP reference boundary

The executable reference in `riscv/isa/src/pmp.rs` follows the base PMP rules in the
[RISC-V Privileged Architecture, Version 20260120, §2.1.7](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#pmp).
This is the current official release used for these cases; the links below point to its normative
anchors.

## Modeled semantics

- An access is one physical memory operation over a nonempty byte span. Entries are checked in
  ascending index order; the first entry that overlaps any byte wins, and it must cover the whole
  span or the operation fails. See [`pmp_entry_priority`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_entry_priority)
  and [`pmp_full_match_required`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_full_match_required).
- OFF matches nothing; TOR is `[pmpaddr[i-1] << 2, pmpaddr[i] << 2)` with zero as entry 0's lower
  bound; NA4 is one four-byte naturally aligned range; NAPOT decodes its low-order address bits.
  An empty or reversed TOR range matches nothing. See [`pmp_a_field_off`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_a_field_off),
  [`pmp_a_field_tor`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_a_field_tor),
  and [`pmp_napot_encoding_low_bits`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_napot_encoding_low_bits).
- A locked entry enforces R/W/X permissions in every privilege mode. An unlocked matching entry
  is ignored by M-mode, while S/U permissions are enforced. No matching entry allows M-mode; it
  denies S/U when at least one PMP entry exists. With zero entries, there is no PMP check. See
  [`pmp_cfg_permissions`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_cfg_permissions),
  [`pmp_rwx_check`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_rwx_check),
  [`pmp_l_bit_m_mode_enforcement`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_l_bit_m_mode_enforcement),
  and [§2.1.7.1.3, “Priority and Matching Logic”](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#2-1-7-1-3-priority-and-matching-logic).
- A locked entry ignores writes to its config/address; a locked TOR entry also protects the
  preceding address register. An OFF entry can be locked. See [`pmp_l_bit_function`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_l_bit_function)
  and [`pmp_l_bit_write_protection`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_l_bit_write_protection).
- Grain `G` means a minimum region size of `2^(G+2)` bytes. See
  [`pmp_region_granularity_g`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_region_granularity_g).
  NA4 is unavailable for `G >= 1`;
  effective NAPOT/TOR address values obey the spec's grain masks. See
  [`pmp_na4_select_restriction`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_na4_select_restriction),
  [`pmp_napot_addr_read_mask`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_napot_addr_read_mask),
  and [`pmp_tor_off_addr_read_mask`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_tor_off_addr_read_mask).

## Conformance boundary

- `Parameters` and the entry slice are inputs, not board claims. The spec permits 0, 16, or 64
  entries, with lower indices implemented first; it also makes PMP CSR fields WARL, permits
  read-only-zero fields, and allows `pmpaddr` to implement fewer physical address bits. The
  reference accepts effective physical address widths through the spec's 56-bit RV64 encoding
  (with narrower widths also parameterized). See
  [`pmp_addr_encoding`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_addr_encoding).
  The matcher remains parameterized; Pocket's CSR choices are separate, below.
  See [`pmp_entry_count`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_entry_count),
  [`pmp_csrs_warl_access`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_csrs_warl_access),
  and [`pmp_addr_warl`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_addr_warl).
- Entries passed to `check` are effective CSR readback values. WARL coercion and CSR probing are
  outside the reference. For effective R=0/W=1, which the spec calls reserved in the collective
  WARL R/W/X field, the reference returns `Unspecified` when those rights would be enforced; it
  does not invent an allow or deny encoding. See [`pmp_rwx_warl`](https://docs.riscv.org/reference/isa/v20260120/priv/machine.html#norm:pmp_rwx_warl).
- The lock helpers model only base-PMP write protection. They do not model reset, CSR packing,
  MPRV's effective privilege selection, misaligned-operation decomposition, page-table accesses,
  PMAs, or Smepmp (`mseccfg` / RLB / MMWP). The caller supplies the effective privilege and one
  already formed physical operation.
- `Decision::Deny` means this operation fails the PMP check; it is not a boot policy, a permanent
  deny entry, or a claim that the hardware implements any particular deny configuration.

## Pocket CSR state

- [`pmp.rs`](../riscv/isa/src/pmp.rs) declares the entry count, bus-width physical addresses,
  grain, CSR bases and address mask. The count is the smallest nonzero architectural bank; the
  selected grain makes OFF, TOR, NA4 and NAPOT writable. The Spade core checks each complete
  four-byte fetch and naturally aligned 1/2/4-byte load or store against all 16 entries.
- Reset clears all configuration and address registers. Reserved config bits read zero; the
  reserved write-without-read encoding is coerced by clearing W. Address bits outside the
  declared physical width read zero. Other config and address bits retain their written values.
- A locked config byte and its address ignore writes until reset. A locked TOR byte also blocks
  writes to its predecessor's address, including across config CSR boundaries. Other bytes in
  the same config CSR remain independently writable.
- The core runs only in M-mode. Unlocked matching entries bypass permission checks but still require
  a full-span match; locked entries enforce permissions. No match allows M-mode. Reset leaves every
  entry OFF, so enforcement starts with
  unrestricted M-mode accesses; software must configure and lock policy explicitly before relying
  on PMP. The core does not install a boot policy or assume entries are locked.
- Kernel code and writable data/stack now occupy distinct aligned RAM windows and the requested
  RX and RW rights encode as separate PMP entries. This is a representable layout, not installed
  or enforced W^X. The current write-only framebuffer, console and exit requests cannot be
  represented exactly by base PMP; whole-machine boot policy remains #71.
- Denied fetch, load and store operations raise access-fault causes 1, 5 and 7 respectively.
  `mepc` names the denied fetch address or faulting instruction, and `mtval` names the denied
  address.
- The core does not implement S/U mode, MPRV, paging, Smepmp, misaligned access decomposition, or
  PMAs. Misaligned loads and stores retain the core's existing misalignment-fault behavior.
- [`tb_pmp.v`](../riscv/verify/tb_pmp.v) runs CSR instructions through the core; the shared fixture
  bench checks the same supported matcher cases as Rust, and core tests verify access-fault state
  and that denied requests never reach the bus.

## Simulator enforcement

- The ISA simulator checks M-mode accesses against the Pocket CSR state using the reference
  matcher. Locked permissions apply; unlocked matches still require a full-span match. Fetch,
  loads, stores, LR/SC, and atomic read-modify-write operations are checked before their bus
  transactions. Atomic read-modify-write requires both read and write permissions.
- Misaligned data and atomic operations trap before PMP checks. Fetch first checks its two-byte
  read; a 32-bit instruction then checks the complete four-byte read before issuing it. A denied
  operation does not reach the bus. The first fetch read can already have occurred when the
  four-byte read is denied.
- Faults report instruction/load/store access-fault causes 1/5/7 and the denied physical operation's
  starting address. With a handler, `mepc` is the faulting instruction's PC; without one, the
  simulator returns the trap without writing the trap CSRs, as for its other traps.
- The simulator is not cycle-accurate PMP hardware. Unlike the core's four-byte fetch, it supports
  compressed instructions and performs a preliminary halfword fetch; it also implements atomics
  that the core traps. Its bus interface cannot report device or PMA faults.

## Shared fixtures

[`riscv/verify/pmp_cases.txt`](../riscv/verify/pmp_cases.txt) is whitespace-delimited so a Rust
test and a SystemVerilog testbench can read the same source without a generator or Python:

```text
case <id> <op> <pa_bits> <G> <priv> <access> <address_hex> <size> <entry_count> <index> <value_hex> <expected>
entry <id> <index> <cfg_hex> <pmpaddr_hex>
```

`op` is `access`, `cfg`, or `addr`. Privilege is `U`, `S`, or `M`; access is `R`, `W`, or `X`.
Access expectations are `allow`, `deny_no_match`, `deny_partial`, `deny_rights`, or
`unknown_reserved`; CSR-write expectations are the expected effective value in hex. Omitted
entries are OFF/zero. Entry counts are the spec's 0/16/64 choices. Each entry row belongs to the
most recent case and names its index, so a bench can stream records, initialize its 64-entry
array to OFF, and run a case when the next `case` record arrives. The Rust fixture runner in
`pmp.rs` reports the case ID on failure. Cases with Pocket's 32-bit width, grain zero, 16 entries,
and M privilege also run against the simulator's effective CSR state. Other cases do not exercise
unsupported simulator privilege modes.

The RTL fixture bench uses cases reducible to the core's 32-bit addresses, G=0, and at most 16
entries; the standalone matcher also checks U/S fixture permissions. Rust continues to run the full
parameterized reference fixture set, including 64 entries, wider address spans and nonzero grain.

## HAL policy boundary

[`hal::protection`](../os/hal/src/protection.rs) defines an allocator-free, target-neutral
installation seam. Backends advertise representable rights per execution context, address width
and byte granularity; callers receive requested and effective policy separately. Unsupported
contexts, unrepresentable ranges or rights, no-ops, scope changes and widened rights are explicit
errors.

[`hal::protection::pmp`](../os/hal/src/protection/pmp.rs) encodes Pocket's 16-entry,
32-bit, grain-zero PMP as NA4, NAPOT, or a two-entry TOR. It rejects reserved rights,
overlap, unaligned ranges, out-of-width addresses, TOR tops that do not fit, and exhausted
capacity. The pure encoder can model both lock states; unlocked entries do not enforce M-mode
rights. The injectable installer accepts only locked M-mode requests, one region at a time,
and preserves existing entries. It refuses overlapping entries and does not reuse an OFF
address that an existing TOR entry depends on.

The direct CSR transport is exposed only for RV32 and has an unsafe constructor: its caller
must establish Pocket's CSR parameters, exclusive ownership, and safe execution through every
intermediate and final configuration. Writes can irrevocably lock entries or fault the running
machine; a successful readback is not proof that the current code, stack or trap handler is
safe. CSR traps themselves are not caught. There is no boot installation, discovery, rollback,
or catch-all: unmatched M-mode addresses remain allowed, not denied. Host tests use Pocket's
CSR reference and do not establish hosted OS support.

The installer checks address writes and the complete CSR bank after configuration. Any
readback mismatch reports the expected and observed register with `PossiblyPartial`, even if
a lock has already taken effect. Preflight failures leave state unchanged. A successful result
reports the requested region and rights only after exact readback; it does not claim coverage
of unmapped gaps or a whole machine policy.

## Pocket boot-policy decision

The current `Pocket::REGIONS` table is not exactly encodable as one boot policy. The
`pocket_pmp_preflight_rejects_the_exact_map_without_widening` test derives requests from that
table and checks every region with the pure encoder before any CSR transport can be called:

- `memory0` (code), `dataram0` (data/stack), `timer`, `mailbox0`, and `memory1` each encode as
  one NAPOT entry.
- `framebuffer0`, `console0`, and `exit0` request write-only rights. Base PMP reserves `R=0,
  W=1`; the reference leaves that behavior unspecified, and Pocket's CSR model clears `W`.
  The encoder therefore rejects all three. Giving any of them `RW` is encodable but would
  widen the requested read permission; giving it no permissions would lose requested writes.
- A locked, full-physical-address-space NAPOT entry with no permissions is encodable by itself.
  The matcher test places it after explicit entries to demonstrate that it can deny an unmapped
  access, and that placing it first shadows the explicit entries. This is only a matcher proof:
  no complete exact policy can be installed while the three write-only requests remain.

The companion matcher test uses separate code, data/stack, and timer rows, checks code fetch and
read versus denied writes, data and stack reads and writes versus denied fetches, boundary-spanning
accesses, and the timer's split 64-bit counter/compare accesses. It puts the catch-all at the final
PMP index and checks the machine-mode no-match rule: without a catch-all, an unmapped access is
allowed. Entry, trap, text, and read-only data occupy `memory0` (requested RX); initialized data,
BSS, and the downward-growing stack occupy `dataram0` (requested RW). The image and boot checks
exercise initialized data, BSS clearing, and the reserved stack. This is not enforced W^X.

Pocket has 16 entries, a 32-bit physical address width, and grain zero. The split map needs at
least nine entries if each declared region uses one NAPOT entry: code, data/stack, framebuffer,
console, exit, timer, mailbox, DRAM, and a final
full-space catch-all. That budget is not an installable-policy claim: the three write-only
regions remain unrepresentable, and any TOR decomposition or additional region costs more
entries. No-match cannot substitute for the catch-all because unmatched M-mode operations are
allowed.

No production boot installation or lock is enabled. Reset leaves all entries OFF, so M-mode
remains unrestricted. The backend locks each accepted region as it is installed; locked entries
and a locked TOR predecessor remain write-protected until reset. A later failure can leave a
possibly-partial, irreversible configuration, and CSR traps are not caught. Exact rights and
capacity must be established before the first CSR write, and every intermediate state must keep
the current instruction stream, stack, timer path, and trap path usable. Until the write-only
policy has a reviewed resolution and that transition is proved, this issue remains blocked at
preflight rather than boot enforcement.

The `pmp-target` verification step links the RV32 installer without an allocator. Its
[`pmp-link`](../os/hal/tests/pmp-link/src/main.rs) harness retains the code but never calls it.

Every backend `Err` and `Unsupported` or `Unrepresentable` rejection carries an
`InstallEffect`. `NotApplied` is valid only when the backend can guarantee protection state was
unchanged; uncertain or incomplete side effects must be reported as `PossiblyPartial`, optionally
with an observed policy snapshot. If a backend reports an installed policy with a different
region or context, or with widened rights, the error preserves that observed policy as
`Applied(effective)`.
