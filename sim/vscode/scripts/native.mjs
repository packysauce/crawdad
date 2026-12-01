// Build the model binding and put it where the extension can require it.
//
// One cargo build, then an install: Node loads `out/model.node` at activation. The artifact name
// is the platform's, which is the only thing this script knows that cargo does not.
//
// The install is a rename, not a copy over the destination. Overwriting an executable in place
// leaves macOS's cached code-signature state for that inode stale, and the *next* process to map
// the file is killed with SIGKILL ("Killed: 9") even though `codesign --verify` says the bytes
// are valid — and they will be, because the bytes are identical. A rename installs a fresh inode,
// and a dev host that has the old one mapped keeps its copy until it reloads.
//
//   node scripts/native.mjs

import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, renameSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const napi = join(root, "sim", "napi");

const cargo = process.env["CARGO"] ?? "cargo";
execFileSync(cargo, ["build", "--release", "--quiet", "--manifest-path", join(napi, "Cargo.toml")], {
  stdio: "inherit",
});

const artifact = {
  darwin: "libcrawdad_napi.dylib",
  linux: "libcrawdad_napi.so",
  win32: "crawdad_napi.dll",
}[process.platform];

if (artifact === undefined) {
  throw new Error(`crawdad: no binding name for ${process.platform}`);
}

const out = join(extension, "out");
mkdirSync(out, { recursive: true });

const staged = join(out, `model.node.${process.pid}.tmp`);
copyFileSync(join(napi, "target", "release", artifact), staged);
renameSync(staged, join(out, "model.node"));
rmSync(staged, { force: true });
console.log("wrote out/model.node");
