// The files a webview page is built from.
//
// Two windows now read the model — the report and the signal trace — so the rule that was in
// the extension lives here once: the role block the generator emits (`:root { --text: … }`) goes
// in front of whichever stylesheet the window uses, so a page has its palette before it has a
// rule that wants one.

import { readFile } from "node:fs/promises";
import { join } from "node:path";

import type { Page } from "./webview";

/** Assemble a page from the extension's own files and a model (or a payload shaped like one). */
export async function pageFor(
  extensionPath: string,
  model: string,
  cssFile: string,
  appFile: string,
  entry = "crawdadRender",
): Promise<Page> {
  const roles = (JSON.parse(model) as { css?: string }).css ?? "";
  const stylesheet = await readFile(join(extensionPath, "media", cssFile), "utf8");
  const app = await readFile(join(extensionPath, "out", appFile), "utf8");
  return { model, css: `${roles}\n${stylesheet}`, app, entry };
}
