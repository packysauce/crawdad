#!/usr/bin/env bash
# What this box can actually build, and with which tool. Run `make tools`.
#
# Quartus has no macOS build, so the bitstream runs in an amd64 container there and natively
# on Linux. Everything else is a host tool; iverilog and verilator come from swim's bundle.
set -uo pipefail
cd "$(dirname "$0")/.."

bucket="$(dirname "$(command -v swim 2>/dev/null || echo /nonexistent/swim)")"
[ -d "$HOME/.local/share/swim/bin/oss-cad-suite/bin" ] && \
  bucket="$HOME/.local/share/swim/bin/oss-cad-suite/bin"

say() { printf '  %-12s %s\n' "$1" "$2"; }
found() { command -v "$1" >/dev/null 2>&1; }

echo "host tools"
say swim       "$(found swim && swim --version 2>/dev/null | head -1 || echo MISSING)"
say cargo      "$(found cargo && cargo --version || echo MISSING)"
say rustc      "$(found rustc && rustc --version || echo MISSING)"
say iverilog   "$(PATH="$bucket:$PATH" found iverilog && PATH="$bucket:$PATH" iverilog -V 2>/dev/null | head -1 || echo MISSING)"
say verilator  "$(PATH="$bucket:$PATH" found verilator && PATH="$bucket:$PATH" verilator --version || echo MISSING)"
say rust-riscv "$(rustup target list --installed 2>/dev/null | grep -q riscv32i && echo installed || echo MISSING)"
say pf         "$(found pf && echo "$(command -v pf)" || ([ -x "$HOME/.venvs/pf/bin/pf" ] && echo "$HOME/.venvs/pf/bin/pf" || echo MISSING))"

# The six bare-metal targets in rust-toolchain.toml, asked of the toolchain that file selects. A
# target missing here is the difference between `make kernel` working and a link error naming a
# newlib the box never had.
echo "rust targets"
channel="$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml 2>/dev/null | head -1)"
say channel    "${channel:-MISSING (rust-toolchain.toml)}"
installed="$(rustup target list --installed 2>/dev/null)"
for target in riscv32i-unknown-none-elf riscv32im-unknown-none-elf \
              riscv32imac-unknown-none-elf riscv64gc-unknown-none-elf \
              x86_64-unknown-none aarch64-unknown-none-softfloat; do
  if printf '%s\n' "$installed" | grep -qx "$target"; then
    say "$target" installed
  else
    say "$target" MISSING
  fi
done

echo "bitstream (Quartus)"
if found quartus_sh; then
  say quartus "native: $(command -v quartus_sh)"
else
  for rt in docker podman; do
    if found "$rt" && "$rt" info >/dev/null 2>&1; then
      img="${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"
      if "$rt" image inspect "$img" >/dev/null 2>&1; then
        say quartus "$rt, $img (local)"
      else
        say quartus "$rt, $img (not pulled: make quartus-image)"
      fi
      exit 0
    fi
  done
  say quartus "MISSING (install docker or podman, or build on Linux)"
fi
