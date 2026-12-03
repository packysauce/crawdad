# x86-64 protection mapping design

This is a candidate **bare-metal**, Intel 64, IA-32e first-stage paging design, not a backend.
The [Intel 64 and IA-32 SDM, Vol. 3A, chapters 4 and 11](https://www.intel.com/content/dam/www/public/us/en/documents/manuals/64-ia-32-architectures-software-developer-system-programming-manual-325384.pdf)
defines paging, access rights, page faults, TLB invalidation and memory types. Other vendors and
extensions need their own verification.

## Prerequisites and mapping

- The caller owns a live address space and page-table memory, has authority to modify it, knows
  its CR3/PCID and paging mode, and provides mapped frames. `Region` means linear virtual
  addresses, not physical addresses. Capabilities are for a selected address space and effective
  privilege, not for the processor in general.
- For the examples below assume 4-level paging, 4 KiB pages, present entries, all ancestors
  permitting the stated access, `CR0.WP=1`, execute-disable supported and `IA32_EFER.NXE=1`;
  no protection keys, SMEP, SMAP, virtualization restrictions or other independent restrictions.
  A 5-level mode or larger pages changes the address and granularity checks. If an existing large
  mapping must be split, table memory and a safe update protocol are required.
- Paging combines U/S and R/W across the walk; XD at any level blocks instruction fetch. A
  present page accessible to the selected privilege is readable, R/W allows writes, and XD
  disables execution. A non-present entry can deny all access, but also removes the translation.
  User and supervisor permissions are coupled: granting user access is not a promise of denying
  supervisor access. `CR0.WP`, SMEP, SMAP and protection keys change effective permissions.
- Memory type depends on PAT/PWT/PCD and MTRRs, not R/W/X. A future backend must preserve or
  explicitly manage these settings and frame aliases. The neutral request does not express them.

For a 4 KiB-aligned, already mapped low-half user page under those assumptions:

| requested rights | candidate | qualification |
|---|---|---|
| `r-x` | present, user, read-only, XD clear | representable for user; supervisor effects are separate |
| `rw-` | present, user, writable, XD set | representable for user |
| `---` | non-present | denies access but loses translation; restoration needs retained mapping state |
| `-w-` or `--x` | none | ordinary page bits cannot deny data reads while permitting writes or fetches; reject, do not add `r` |

These are examples, not an exhaustive rights table. An unaligned byte-sized region cannot be
installed exactly with 4 KiB pages. If NX is unavailable or disabled, `rw-` cannot be advertised
under these assumptions. Protection keys may change the answer and require their own context and
state analysis; they are not silently assumed.

Four-level addresses are canonical only when bits 63:48 replicate bit 47. For example,
`0xffff800000001000` is canonical, while `0x0000800000000000` is not. The neutral 48-bit
preflight rejects the former and admits the latter; a 64-bit capability admits both, so a real
backend must check canonicality and the whole range itself. See the [common gaps](protection.md).

## Install and faults

Validate the mapping, all affected contexts and resources before mutation. Coordinate page-table
updates and invalidation on every CPU that can use the address space, including PCID/global
translations as applicable; use the SDM's invalidation rules, not just a local store to a PTE.
Report success only after the promised visibility is established. Failure after modification or
an incomplete shootdown is `PossiblyPartial` unless the actual effect is known.

Paging violations generate `#PF` with an error code and a fault address in CR2; a noncanonical
linear address can instead raise `#GP` or `#SS`. These are later execution faults, not the trait's
installation errors, and require an independently designed handler.

## Hosted OS is a different design

User code cannot install CR3 entries or perform privileged invalidation. An OS-mediated backend
would need an actual OS and process mapping, and must follow that OS's API and effective
permissions. For example, Linux [`mprotect(2)`](https://man7.org/linux/man-pages/man2/mprotect.2.html)
operates on the calling process's pages, may add permissions depending on architecture and process
state, and reports errors and SIGSEGV differently from bare metal. Do not equate syscall success
with exact effective rights or assume every failure is side-effect-free without an OS guarantee.
