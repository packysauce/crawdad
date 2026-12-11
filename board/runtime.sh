#!/usr/bin/env bash
# How to reach Quartus, shared by every script that needs it.
#
# Sourced, not run. Sets two things:
#
#   IMG   the container image (QUARTUS_IMAGE overrides it)
#   q()   run a command with Quartus on its PATH -- natively if `quartus_sh` is here, in the
#         container otherwise
#
# Native where Quartus exists (x86-64 Linux), a container everywhere else. `docker` and `podman` are
# the same command line; QUARTUS_RUNTIME overrides the choice.
#
# Running the amd64 image on an x86-64 host is *native* -- the `-apple-silicon` tag names the use case
# the image was published for, not its architecture. A one-LUT fit is 13 seconds there against ten
# minutes under Rosetta on an Apple Silicon host, which is the difference between an experiment being
# a coffee and being an afternoon.
#
#   board/quartus.sh    the shipping flow: build the Spade, fit the Pocket, reverse the bitstream
#   board/bitstream.sh  the lab: fit one directory, diff two bitstreams

IMG="${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"

if command -v quartus_sh >/dev/null 2>&1; then
  RT=""
else
  RT="${QUARTUS_RUNTIME:-}"
  if [ -z "$RT" ]; then
    for candidate in docker podman; do
      if command -v "$candidate" >/dev/null 2>&1 && "$candidate" info >/dev/null 2>&1; then
        RT="$candidate"
        break
      fi
    done
  fi
  if [ -z "$RT" ]; then
    echo "error: no quartus_sh on PATH and no docker/podman daemon answering" >&2
    echo "       install one, or run this on a Linux box with Quartus. See \`make tools\`" >&2
    exit 1
  fi
  "$RT" image inspect "$IMG" >/dev/null 2>&1 || {
    echo "error: $RT does not have $IMG; run \`make quartus-image\` (about 19 GB)" >&2
    exit 1
  }
fi

# The classic foot-gun: `quartus_map && quartus_fit && quartus_cpf` looks like the whole flow and is
# not. The **Assembler** is what writes the `.sof`, so `quartus_cpf` fails on a file that does not
# exist while every step before it reports success. `quartus_sh --flow compile` is every step in the
# right order; use it unless you have a reason.
q() {
  if [ -z "$RT" ]; then "$@"; else
    "$RT" run --rm --platform linux/amd64 -e HOME=/tmp -v "$PWD:/work" -w /work "$IMG" "$@"
  fi
}
