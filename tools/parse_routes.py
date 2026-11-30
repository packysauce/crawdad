#!/usr/bin/env python3
"""Turn a mistral-cv decompiled bitstream (.bt) into drawable route paths.

  mistral-cv decomp 5CEBA4F23C8 ap_core.rbf ap_core.bt
  python3 tools/parse_routes.py ap_core.bt routes.json

The .bt has one "r <destination> <source>" line per configured routing resource;
chaining them from a block port to the next block port gives complete paths.
Node coordinates are the 2nd and 3rd dotted fields (tile X, tile Y).
"""
import collections
import json
import re
import sys


def main(bt_path, out_json):
    routes = []
    for line in open(bt_path, errors="ignore"):
        if not line.startswith("r "):
            continue
        parts = line.split()
        if len(parts) >= 3:
            routes.append((parts[1], parts[2].split(";")[0]))

    by_src = collections.defaultdict(list)
    for dst, src in routes:
        by_src[src].append(dst)

    def coords(node):
        m = re.match(r"([A-Z0-9]+)\.(\d+)\.(\d+)", node)
        return (int(m.group(2)), int(m.group(3))) if m else None

    # a block port looks like LAB.048.023.0:FFT1, a routing resource has no colon
    chains = []
    for _, src in routes:
        if ":" not in src:
            continue
        path, cur = [src], src
        for _ in range(40):
            nxt = by_src.get(cur)
            if not nxt:
                break
            step = nxt[0]
            path.append(step)
            if ":" in step:
                break
            cur = step
        if len(path) > 1 and ":" in path[-1]:
            pts = [pt for pt in (coords(n) for n in path) if pt is not None]
            if len(pts) == len(path):
                chains.append([c for pt in pts for c in pt])

    json.dump(chains, open(out_json, "w"), separators=(",", ":"))
    hops = sum(len(c) // 2 - 2 for c in chains)
    print(f"{len(routes)} routed resources -> {len(chains)} block-to-block paths, {hops} hops -> {out_json}")


if __name__ == "__main__":
    main(*(sys.argv[1:3] or ["ap_core.bt", "routes.json"]))
