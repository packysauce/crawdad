// Build the model binding and put it where the extension can require it.
//
// One cargo build, then a copy: Node loads `out/model.node` at activation. The artifact name is
// the platform's, which is the only thing this script knows that cargo does not.
//
//   node scripts/native.mjs

import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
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

mkdirSync(join(extension, "out"), { recursive: true });
copyFileSync(join(napi, "target", "release", artifact), join(extension, "out", "model.node"));
console.log("wrote out/model.node");
