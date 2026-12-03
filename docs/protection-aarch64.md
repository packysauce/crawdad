# AArch64 protection mapping design

This is a candidate **bare-metal**, Arm A-profile stage-1 EL1&0 translation design, not a backend.
The [Arm Architecture Reference Manual, A-profile, VMSA](https://developer.arm.com/documentation/ddi0487/maa/-Part-D-The-AArch64-System-Level-Architecture/-Chapter-D8-The-AArch64-Virtual-Memory-System-Architecture)
describes translation, descriptors, attributes, aborts and TLB maintenance.
Arm's guides explain [memory attributes and hierarchical controls](https://support.arm.com/documentation/102376/0100/Describing-memory-in-AArch64?lang=en)
and [execution permissions](https://support.arm.com/documentation/102376/0200/Permissions/Execution-permissions).

## Prerequisites and mapping

- The caller owns the translation regime, TTBR/address-space identity, table memory and mapped
  frames, and can configure and maintain them at the required exception level. `Region` means
  virtual addresses for this regime, not physical addresses. EL2, stage 2, EL3, security state
  and hosted processes are separate contexts, not aliases for EL1&0.
- For the examples assume a supported 4 KiB granule, an enabled EL1&0 MMU, valid page
  descriptors with access flag set, permissive table-level controls, no stage-2 or optional
  permission overlay restrictions, and a normal-memory mapping. TCR, TTBR, MAIR, security
  state, implemented features and control bits must be known. Other granules and block
  descriptors change alignment and splitting requirements.
- Stage-1 AP permissions couple EL0 and EL1 data access; UXN and PXN constrain instruction
  fetch independently, subject to the architecture's other permission rules. A valid ordinary
  page with EL0 write access is also readable there. An invalid descriptor can deny all access
  but removes the translation. A backend must consider the effects on both levels.
- AttrIndx selects MAIR memory attributes, and shareability is separately specified. Device
  and normal memory are not interchangeable; preserve the chosen attributes and aliasing rules.
  The neutral request cannot name or verify them.

For a 4 KiB-aligned, already mapped low-address EL0 page under those assumptions:

| requested rights | candidate | qualification |
|---|---|---|
| `r-x` | EL0 read-only, UXN clear, PXN set | representable for EL0; EL1 data access remains separately relevant |
| `rw-` | EL0 read/write, UXN and PXN set | representable for EL0 |
| `---` | invalid descriptor | denies access but loses translation; restoration needs retained mapping state |
| `-w-` | none | ordinary AP encoding does not grant EL0 write without read; reject, do not add `r` |

These examples are not an exhaustive table. Execution-only and other combinations require
feature- and regime-specific analysis, not an inference from UXN alone. A byte-sized unaligned
region cannot be installed exactly using 4 KiB pages. TCR configuration and implemented address
features determine valid virtual ranges, including high ranges and possible tagged addresses;
the neutral width check cannot describe all of them. See the [common gaps](protection.md).

## Install and faults

Validate the existing mapping, both privilege levels and resources before mutation. Own or
preallocate properly aligned page-table storage, split blocks as needed, and apply the
architecture's required break-before-make, barriers and TLBI sequence for the specific change.
Coordinate visibility and invalidation across affected PEs and address-space identifiers.
Do not return success until the promised effect is visible; uncertain partial updates or
invalidation require `PossiblyPartial`.

Translation and permission failures can raise instruction or data aborts. A handler must interpret
the applicable ESR_ELx and FAR_ELx and their validity rules; those later faults are not
`ProtectionBackend::Error`.

## Hosted OS is a different design

An application cannot directly own TTBRs or execute privileged table maintenance. A hosted
backend must be designed for a selected OS and its process-mapping API. Linux
[`mprotect(2)`](https://man7.org/linux/man-pages/man2/mprotect.2.html), for example, has its own
alignment, mappings, error and SIGSEGV semantics and may permit more access than requested.
Syscall acceptance alone does not establish exact rights or a no-side-effect failure.
