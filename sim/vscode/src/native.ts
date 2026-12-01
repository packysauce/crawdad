// The table, in this process.
//
// `cargo run -- --json` gave the model a subprocess, a PATH assumption (a Dock-launched editor
// has no `~/.cargo/bin`) and a process launch per refresh. `sim/napi` builds the same renderer as
// a Node-API binding, so the model is a function call — and when the binding is missing, the
// subprocess is still there, because a fresh clone should open without a native build.

import { join } from "node:path";

interface Binding {
  /** The model `cargo run -- --json` prints, from the same renderer. */
  modelJson(root: string): string;
  /** The page's stylesheet, for a target that draws the tree itself. */
  pageStylesheet(): string;
}

let binding: Binding | undefined;
let tried = false;

/** The binding, if it was built; `undefined` is the reason the caller has a fallback. */
export function native(): Binding | undefined {
  if (!tried) {
    tried = true;
    try {
      // eslint-disable-next-line @typescript-eslint/no-var-requires
      binding = require(join(__dirname, "model.node")) as Binding;
    } catch {
      binding = undefined;
    }
  }
  return binding;
}
