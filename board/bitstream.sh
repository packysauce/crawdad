#!/usr/bin/env bash
# The bitstream lab: fit one directory, and diff two bitstreams at the bit.
#
#   board/bitstream.sh fit <dir> [<project>]  fit `<dir>/<project>.qsf` (default: the only `.qsf` there),
#                                            leave `<dir>/output_files/<project>.rbf`
#   board/bitstream.sh diff <a.rbf> <b.rbf>  what changed, clustered -- `soc bitdiff`
#
# # Why `quartus_sh --flow compile`
#
# The chain `quartus_map && quartus_fit && quartus_cpf` reads like the same thing and is not: the
# **Assembler** (`quartus_asm`) is what writes the `.sof`, so `quartus_cpf` fails on a file that does
# not exist — after every step has reported success. That cost an afternoon. `--flow compile` is every
# step in the order it has to happen.
#
# # Why uncompressed
#
# `board/quartus.sh` compresses the bitstream, which is right for shipping and useless here: a
# one-LUT change rewrites everything downstream of it, so a diff of compressed streams is noise. The
# lab asks for the plain form.
#
# # The control
#
# Before believing any diff, fit the *same* directory twice and run `diff` on the two: it must report
# `identical`. If it does not, the fitter is not deterministic at this effort and every number you are
# about to read is noise with a story attached.
set -euo pipefail
# A path on the command line is relative to where it was typed, not to the repo.
invoked_from="$PWD"
cd "$(dirname "$0")/.."

case "${1:-}" in
  fit)
    dir="${2:?usage: board/bitstream.sh fit <dir> [<project>]}"
    case "$dir" in /*) ;; *) dir="$invoked_from/$dir" ;; esac
    if [ -n "${3:-}" ]; then
      top="$3"
      [ -f "$dir/$top.qsf" ] || { echo "error: $dir/$top.qsf not found" >&2; exit 1; }
    else
      # one project per directory is the lab's convention; more than one is a decision, not a guess
      set -- "$dir"/*.qsf
      [ "$#" -eq 1 ] && [ -f "$1" ] || {
        echo "error: $dir holds $# .qsf files; name the project: fit <dir> <project>" >&2
        exit 1
      }
      top="$(basename "$1" .qsf)"
    fi
    here="$PWD"
    cd "$dir"
    # absolute, because `q` mounts the current directory at /work
    dir="$PWD"
    . "$here/board/runtime.sh"
    q quartus_sh --flow compile "$top" >/dev/null
    q quartus_cpf -c "output_files/$top.sof" "output_files/$top.rbf" >/dev/null
    echo "ok: $dir/output_files/$top.rbf"
    ;;
  diff)
    a="${2:?usage: board/bitstream.sh diff <a.rbf> <b.rbf>}"
    b="${3:?usage: board/bitstream.sh diff <a.rbf> <b.rbf>}"
    case "$a" in /*) ;; *) a="$invoked_from/$a" ;; esac
    case "$b" in /*) ;; *) b="$invoked_from/$b" ;; esac
    cargo run -q --manifest-path riscv/soc/Cargo.toml -- bitdiff "$a" "$b"
    ;;
  *)
    echo "usage: board/bitstream.sh fit <dir> [<project>]" >&2
    echo "       board/bitstream.sh diff <a.rbf> <b.rbf>" >&2
    exit 1
    ;;
esac
