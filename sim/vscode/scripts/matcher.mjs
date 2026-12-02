// The problem matcher, against rustc's real words.
//
// A matcher is a regex pair in the manifest, and nothing in the editor tells you when it has
// stopped matching: the build still fails, the task still goes red, and the Problems pane just
// stays empty. So this compiles files that cannot compile cleanly and runs the contributed
// pattern over rustc's own output — the same lines the task's terminal carries, with paths
// relative to the crate cargo compiles.
//
//   node scripts/matcher.mjs

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");

const { KERNEL } = await import(join(extension, "out", "build.js"));
const { resolveCargo } = await import(join(extension, "out", "cargo.js"));
const pkg = JSON.parse(await readFile(join(extension, "package.json"), "utf8"));

const matcher = (pkg.contributes.problemMatchers ?? []).find((item) => item.name === KERNEL.matcher);
assert.ok(matcher !== undefined, `no problem matcher named ${KERNEL.matcher}`);
assert.equal(matcher.fileLocation?.[0], "relative", "rustc prints a path, so the matcher must resolve it");

// The rustc beside the cargo this extension resolves, so a toolchain that is off `PATH` for the
// editor is still found here.
const cargo = resolveCargo();
const rustc = cargo === "cargo" ? "rustc" : join(dirname(cargo), "rustc");

const pattern = matcher.pattern.map((part) => ({ ...part, regexp: new RegExp(part.regexp) }));

/**
 * The diagnostics a grouped problem matcher would make of these lines: one line that names the
 * message, then one that names where. A group that does not complete is dropped, as in the editor.
 */
function diagnostics(lines) {
  const found = [];
  for (let at = 0; at + pattern.length <= lines.length; at += 1) {
    const matched = pattern.map((part, index) => part.regexp.exec(lines[at + index]));
    if (matched.some((match) => match === null)) continue;
    const fields = {};
    for (const [index, part] of pattern.entries()) {
      for (const field of ["severity", "code", "message", "file", "line", "column"]) {
        if (part[field] === undefined) continue;
        const value = matched[index][part[field]];
        fields[field] = value === undefined ? undefined : field === "line" || field === "column" ? Number(value) : value;
      }
    }
    found.push(fields);
  }
  return found;
}

const dir = await mkdtemp(join(tmpdir(), "crawdad-matcher-"));

/** What rustc says about a file that is not clean, compiled the way cargo compiles the kernel. */
async function stderrOf(name, source) {
  await writeFile(join(dir, name), source);
  try {
    const { stderr } = await run(rustc, ["--edition", "2021", "--emit=metadata", name], { cwd: dir });
    // A lint exits zero and still says something; that is the case this is here to read.
    return { failed: false, lines: String(stderr).split("\n") };
  } catch (error) {
    return { failed: true, lines: String(error.stderr ?? "").split("\n") };
  }
}

try {
  const failed = await stderrOf("broken.rs", 'fn main() {\n    let _: u8 = "not a byte";\n}\n');
  assert.ok(failed.failed, "a type error must fail the build, or nothing stops a launch");
  const [error] = diagnostics(failed.lines);
  assert.ok(error !== undefined, `no diagnostic in:\n${failed.lines.join("\n")}`);
  assert.equal(error.severity, "error", "a compile error is an error");
  assert.equal(error.code, "E0308", "with rustc's code");
  assert.equal(error.file, "broken.rs", "in the file rustc named");
  assert.equal(error.line, 2, "at the line rustc named");
  assert.equal(typeof error.column, "number", "and the column");

  const linted = await stderrOf("warned.rs", "fn main() {\n    let unused = 1;\n}\n");
  const [warning] = diagnostics(linted.lines);
  assert.ok(warning !== undefined, `no diagnostic in:\n${linted.lines.join("\n")}`);
  assert.equal(warning.severity, "warning", "a lint is a warning");
  assert.equal(warning.line, 2, "at the line rustc named");

  console.log(`matcher: ok (${matcher.name}: error and warning reach Problems)`);
} finally {
  await rm(dir, { recursive: true, force: true });
}
