// Where `cargo` is.
//
// A webview launched from a terminal inherits that terminal's PATH. An editor launched from the
// Dock does not: the extension host gets the app's environment, which is the login environment
// minus everything a shell profile adds. `~/.cargo/bin` is added by a shell profile, so `cargo`
// is exactly the binary that goes missing — and every window then shows an empty tree.
//
// So the path is resolved rather than assumed: `$CARGO` if it is set, then rustup's home, then
// PATH for the case where it is there after all.

import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export function resolveCargo(): string {
  const configured = process.env["CARGO"];
  if (configured !== undefined && configured.length > 0 && existsSync(configured)) {
    return configured;
  }
  const rustup = join(homedir(), ".cargo", "bin", "cargo");
  return existsSync(rustup) ? rustup : "cargo";
}
