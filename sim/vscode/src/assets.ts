// The files a page is built from, read off disk.
//
// The renderer and its stylesheet ship with the extension; the model comes from the generator,
// which is the only thing that knows what a region is. One rule lives here rather than in both
// callers: the role block the generator emits (`:root { --text: … }`) goes in front of the
// stylesheet, so the page has the palette before it has a rule that uses it.

import { readFile } from "node:fs/promises";
import { join } from "node:path";

import type { Page } from "./webview";

/** Assemble a page from the extension's own files and a freshly generated model. */
export async function page(extensionPath: string, model: string): Promise<Page> {
  const roles = (JSON.parse(model) as { css?: string }).css ?? "";
  const stylesheet = await readFile(join(extensionPath, "media", "report.css"), "utf8");
  const app = await readFile(join(extensionPath, "out", "app.js"), "utf8");
  return { model, css: `${roles}\n${stylesheet}`, app };
}
