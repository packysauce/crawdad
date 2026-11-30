#!/usr/bin/env python3
"""Sanitise Spade's generated Verilog identifiers for Quartus.

Spade emits Verilog escaped identifiers built from path-like names, e.g.

    module \\core::ops::impl#76::wrapping_add[1539] ( ... );

Quartus (22.1) truncates those at the '#' when it instantiates them, so the
hierarchy ends up referring to entities called "core" / "pocket_spade" that do
not exist.  This rewrites every escaped identifier to a plain [A-Za-z0-9_]
name, consistently for definitions and references.
"""
import re
import sys

# an escaped Verilog identifier: backslash followed by non-whitespace
ESCAPED = re.compile(r"\\[^\s]+")


def sanitise(name: str) -> str:
    """Flatten a Spade name into a plain identifier.

    Everything is prefixed with sp_ so that flattened names can never collide
    with a Verilog keyword (input, output, self, ...).
    """
    out = re.sub(r"[^A-Za-z0-9_]", "_", name)
    out = re.sub(r"_{2,}", "_", out).strip("_")
    return "sp_" + out if out else "sp_anon"


def main(src: str, dst: str) -> None:
    text = open(src).read()

    mapping: dict[str, str] = {}
    used: set[str] = set()
    for match in ESCAPED.finditer(text):
        ident = match.group(0)
        if ident in mapping:
            continue
        base = sanitise(ident[1:])
        candidate, i = base, 1
        while candidate in used:
            i += 1
            candidate = f"{base}_{i}"
        used.add(candidate)
        mapping[ident] = candidate

    out = ESCAPED.sub(lambda m: mapping[m.group(0)], text)
    open(dst, "w").write(out)
    print(f"sanitised {len(mapping)} escaped identifiers -> {dst}", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
