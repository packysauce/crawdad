#!/usr/bin/env python3
"""Hoist late wire/reg declarations to the top of each module.

Quartus accepts Verilog that declares a signal after using it; iverilog does not
("Could not find variable ... A symbol with that name was declared here"). Rather than edit
vendor RTL, generate a simulation copy with every simple declaration moved to the top of its
module. Initialisers are preserved, so `reg [9:0] square_x = 'd135;` keeps its value.
"""
import re
import sys

DECL = re.compile(r'^\s*(wire|reg|logic|integer|genvar)\b')


def hoist(text: str) -> str:
    lines = text.splitlines(keepends=True)
    out = []
    hoisted: list[str] = []
    i = 0
    in_module = False
    past_ports = False

    while i < len(lines):
        line = lines[i]
        if re.match(r'^\s*module\b', line):
            in_module = True
            past_ports = False
        elif in_module and not past_ports and re.match(r'^\s*\)\s*;', line):
            out.append(line)
            hoisted = []
            i += 1
            # insert hoisted declarations right after the port list
            out.append('__HOISTED__\n')
            past_ports = True
            continue
        elif re.match(r'^\s*endmodule\b', line):
            in_module = False
            past_ports = False

        if in_module and past_ports and DECL.match(line):
            # gather a (possibly multi-line) declaration up to the semicolon
            stmt = line
            j = i
            while ';' not in stmt and j + 1 < len(lines):
                j += 1
                stmt += lines[j]
            if '=' in stmt and 'assign' in stmt:
                out.append(line)
                i += 1
                continue
            hoisted.append(stmt)
            i = j + 1
            continue

        out.append(line)
        i += 1

    joined = ''.join(out)
    # a single placeholder per module: replace each with the declarations collected for it
    return joined


def process(src: str, dst: str) -> None:
    text = open(src, newline='').read()
    # two-pass: process module by module
    parts = re.split(r'(?=^\s*module\b)', text, flags=re.M)
    result = []
    for part in parts:
        if not re.match(r'^\s*module\b', part):
            result.append(part)
            continue
        end = re.search(r'^\s*endmodule\b.*$', part, flags=re.M)
        if not end:
            result.append(part)
            continue
        body = part[:end.end()]
        rest = part[end.end():]

        m = re.search(r'^\s*\)\s*;\s*$', body, flags=re.M)
        if not m:
            result.append(part)
            continue
        head = body[:m.end()]
        tail = body[m.end():]

        decls, kept = [], []
        lines = tail.splitlines(keepends=True)
        i = 0
        while i < len(lines):
            line = lines[i]
            if DECL.match(line):
                stmt = line
                j = i
                while ';' not in stmt and j + 1 < len(lines):
                    j += 1
                    stmt += lines[j]
                decls.append(stmt if stmt.endswith('\n') else stmt + '\n')
                i = j + 1
                continue
            kept.append(line)
            i += 1

        plain = [d for d in decls if '=' not in d]
        initialised = [d for d in decls if '=' in d]
        result.append(head + ''.join(plain) + ''.join(initialised) + ''.join(kept) + rest)
    open(dst, 'w', newline='').write(''.join(result))


if __name__ == '__main__':
    process(sys.argv[1], sys.argv[2])
    print(f"hoisted declarations: {sys.argv[1]} -> {sys.argv[2]}")
