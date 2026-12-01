// The files a webview page is built from.
//
// Three windows read a payload — the report, the machine and the signal trace — so the rule
// lives here once: the role block the generator emits goes in front of whichever stylesheet the
// window uses, so a page has its palette before it has a rule that wants one. The report's
// stylesheet now travels *with* its model (the crate inlines it for the published page too), so
// a caller can name no stylesheet at all and still get a themed page.

import { readFile } from "node:fs/promises";
import { join } from "node:path";

import type { Page } from "./webview";

/** What a page is made of: an app, its entry, and optionally a stylesheet and a prelude. */
export interface PageFiles {
  app: string;
  entry: string;
  /** A stylesheet in `media/`, when the model does not carry its own rules. */
  css?: string;
  /** A prelude in `out/`, loaded before the app. */
  lib?: string;
}

/** Assemble a page from the extension's own files and a model (or a payload shaped like one). */
export async function pageFor(
  extensionPath: string,
  model: string,
  files: PageFiles,
): Promise<Page> {
  const roles = (JSON.parse(model) as { css?: string }).css ?? "";
  const stylesheet =
    files.css === undefined ? "" : await readFile(join(extensionPath, "media", files.css), "utf8");
  const app = await readFile(join(extensionPath, "out", files.app), "utf8");
  const lib =
    files.lib === undefined ? undefined : await readFile(join(extensionPath, "out", files.lib), "utf8");
  return { model, css: `${roles}\n${stylesheet}`, app, entry: files.entry, lib };
}
