---
description: Rules for the SoC crate — the const-fn layout that generates Spade, Rust and docs.
applyTo: 'riscv/soc/**'
---

# The SoC layout

`riscv/soc/src/spec.rs` is the single source: regions, registers, interrupts, and which
device answers for each. Views in `riscv/soc/src/views/` turn it into
`riscv/src/soc/main.spade`, `riscv/soc/src/consts.rs` and `docs/09-machine.html`.
`make machine` regenerates; `make verify` fails if a view is stale.

## const fn limits (stable Rust, measured)

- Const fns cannot be trait methods: `E0379`. Use inherent `impl` blocks or free fns.
- `&mut impl Trait` in a const fn: `E0015`, because trait methods are not const. The HAL must
  be a concrete struct with inherent const fns.
- No `format!` in const: `E0015`. Text is a build-tool step, never a const.
- No slice *range* indexing (`&xs[..n]`): `E0658`. `slice::split_at` works.
- Enum `==` is not const: use `matches!(x, Kind::Mmio)`.
- `str::eq` and `char::is_ascii_*` on `&str` are not const — write byte-wise helpers
  (`validate::str_eq`, `validate::is_ident`).
- Fixed capacities are unnecessary if the data is an associated const: `&'static [T]` in a
  const item is promoted, so regions may differ in shape.

## Adding a device — the checklist

1. `Region { .. .device("name::name") }` in `spec.rs`. Every `mmio` region must name one, and
   the machine does not compile without it.
2. `riscv/src/soc/name.spade` returning `DeviceOut` (`ready`, `rdata`, `irq`, `tx`, `halt`).
   The `mod` list is generated, so a missing file is a build error naming the path.
3. If the kernel needs it: a branch in `wire()` and a `Need` in `os/hal`. If only the bus
   needs it, do nothing there — `wire` binds what the kernel asks for and `Hal::seal` catches
   omissions.
4. `make machine`, then `make verify`.

## Failure messages

- Bad table: `E0080: riscv/soc/src/spec.rs: the machine table is invalid`.
- Detail: `cargo test --lib` names the region (`size is not a power of two in region console`).
  The assert is `#[cfg(not(test))]`, and the lib is built normally for the bin's tests, so
  plain `cargo test` hits the E0080 first.
