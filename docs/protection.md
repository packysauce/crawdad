# Protection mapping design

These are design notes, not implementations: [x86-64](protection-x86-64.md) and
[AArch64](protection-aarch64.md). Neither a Rust compilation target nor a host test establishes
bare-metal enforcement or hosted OS support. No execution environment has been chosen, so no
backend implementation issues are split out here.

## What the neutral contract actually says

[`hal::protection`](../os/hal/src/protection.rs) describes a nonempty 64-bit byte range,
independent R/W/X booleans and one backend-defined `Context`. Its capability query advertises a
static list of exact rights, one address width and one alignment for base and size. `install`
preflights these, then calls the backend. Success requires the same range and context, with
advertised effective rights no wider than requested; narrowing is returned to the caller.
Unsupported context, range and rights fail before installation. Backend rejections and errors
carry `NotApplied`, `Applied`, or `PossiblyPartial` effects; an invalid success can already have
changed protection and returns the observed policy in `Applied`.

The [compile-time examples](../os/hal/tests/protection_mappings.rs) construct hypothetical
requests and capabilities for both architectures. Their deliberately rejecting test double
exercises preflight only. It never claims to install a page table.

## Gaps a real backend must resolve

- **Address shape.** `address_bits` accepts `[0, 2^bits)`; it cannot describe sign-extended
  high canonical addresses and the noncanonical hole. Setting it to 64 avoids rejecting the
  high half but admits the hole, so the backend must validate the entire range itself before
  touching state. It is not a report of actual virtual-address width in that case.
- **Joint policy.** One request reports rights for one context, not the simultaneous rights of
  every privilege level, alias, address space or translation stage. Hardware changes can affect
  other contexts even when the reported context is correct. A backend must know and preserve
  those effects or refuse; the current result cannot report all of them. Two independent
  installs are not an atomic multi-context policy.
- **Attributes and mapping.** The request has no physical frame, mapping lifetime, memory type,
  shareability, cacheability or device semantics. A context or backend-owned configuration can
  select a fixed pre-existing mapping and attribute policy, but the neutral result cannot express
  or verify those properties. It also cannot distinguish an unmapped page from an accessible
  mapping with no rights.
- **Capabilities are coarse.** One static rights list and alignment cannot express rights that
  vary by address, existing mapping, feature state, other privilege level, or page size. Advertise
  only what is safe for the selected context; check remaining conditions in the backend and
  reject without widening. Neither capabilities nor `install` is const; only the request data
  can be constructed at compile time.
- **Faults and effects.** There is no neutral fault record or delivery API: a backend-specific
  error can report installation failure, not later access faults. `PossiblyPartial` can carry
  only one optional policy snapshot, not all affected pages or contexts. Callers must treat
  uncertain effects as requiring recovery, not assume a rollback.
- **Installation ownership.** The trait does not provide table memory, mapping ownership,
  synchronization, atomic multi-page updates, invalidation/shootdown or a lifetime for a context.
  Those are obligations of the selected implementation and its caller. The API does not prove
  that another CPU observes the policy before success or that a stale context is still valid.

These are design constraints, not reasons to invent an allocator, hide errors, or widen the
contract speculatively. Select a machine and execution environment before changing the interface.
