#!/usr/bin/env python3
"""Draw routed bitstreams where they physically happen.

`mistral-cv routesp` gives the full pip chain of every active route, and each pip's name is a die
coordinate: `H6.040.020.0011` is a horizontal wire at (40, 20). So a routed bitstream is already a
picture — this script just draws it, and the point of drawing it is that some questions are answered by
looking rather than by measuring.

    mistral-cv routesp 5CEBA4F23C8 design.rbf > design.routesp     # on the Linux host
    tools/routemap.py design.routesp -o docs/route-map.html
    tools/routemap.py real.routesp --sample 6 -o docs/route-map.html    # every 6th net, for a big design

Two datasets are drawn when given twice: the first is the default ("test core"), the second is a
toggle ("real core"). Zoom is the wheel, pan is the drag, double-click resets.

What the picture is for: the shortcuts and the clusters. In the real core you can see the horizontal
and vertical bundles, the tile dispatch feeding them, and the places where the fitter had to go around
something — which is the shape of the congestion the router would have to model.
"""
import argparse, json, re
from pathlib import Path

NODE = re.compile(r'^([A-Z0-9]+)\.(\d+)\.(\d+)\.(\d+)$')


def load(path: Path, sample: int):
    nets = []
    for index, line in enumerate(path.read_text(errors='replace').splitlines()):
        fields = line.split()
        if len(fields) < 3:
            continue
        # a route line is: <source port> <pip> ... <sink port>; ports carry a ':' and pips do not
        pips = [field for field in fields[1:-1] if ':' not in field]
        points = []
        for pip in pips:
            match = NODE.match(pip)
            if not match:
                break
            points.append([int(match.group(2)), int(match.group(3)), match.group(1)])
        if len(points) < 2:
            continue
        if index % sample:
            continue
        nets.append({"s": fields[0], "d": fields[-1], "p": points})
    return nets


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('routesp', nargs='+', help='routesp dumps, in draw order')
    parser.add_argument('-o', '--out', default='docs/route-map.html')
    parser.add_argument('--sample', type=int, default=1, help='draw every Nth net of each dump')
    args = parser.parse_args()

    template = (Path(__file__).parent / 'route-map.template.html').read_text()
    names = ['test', 'real', 'third']
    datasets = {}
    for index, dump in enumerate(args.routesp):
        # the first dump is drawn whole -- it is the one you read net by net. Anything after it is a
        # background, so it is sampled: 30k nets of a full core is a hairball, not a picture.
        sample = 1 if index == 0 else args.sample
        datasets[names[min(index, 2)]] = load(Path(dump), sample)

    out = Path(args.out)
    out.write_text(template.replace('__DATA__', json.dumps(datasets)))
    for name, nets in datasets.items():
        segments = sum(len(net['p']) - 1 for net in nets)
        print(f'{name}: {len(nets)} nets, {segments} segments -> {out}')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
