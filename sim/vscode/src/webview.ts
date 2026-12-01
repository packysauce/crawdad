// The webview document: a model, a stylesheet and the app that draws them.
//
// The report is no longer an HTML fragment handed to a browser — the soc crate prints the model
// as JSON, `app.ts` draws it with the editor's own theme, and this function is the only thing
// that knows how the three parts fit together. It stays pure so `scripts/preview.mjs` can render
// the same document outside VS Code.

/** The three pieces a webview page is made of. */
export interface Page {
  /** The report as JSON, from `cargo run -- --json`. */
  model: string;
  /** `media/report.css`, plus the role block that came with the model. */
  css: string;
  /** `out/app.js`, the renderer. */
  app: string;
  /** The global the bootstrap calls. `crawdadRender` unless a page says otherwise. */
  entry?: string;
  /** A shared prelude, loaded as its own script before the app. */
  lib?: string;
}

/**
 * Wrap the pieces in a document the editor will run.
 *
 * Styles are cosmetic and the app also sets a few from script, so `unsafe-inline` is right for
 * them. A nonce in `style-src` would silently switch `unsafe-inline` off and block every style
 * the app applies at runtime. Scripts get the nonce instead.
 */
export function webviewDocument(page: Page, nonce: string): string {
  const csp = [
    "default-src 'none'",
    "style-src 'unsafe-inline'",
    `script-src 'nonce-${nonce}'`,
  ].join("; ");

  // Both blocks are text inside a `<script>`, so a `</script` in either would end it early: in
  // the model it is a title, in the app it would be a string. `\/` is a legal escape in JSON and
  // in a JavaScript string, so the payload survives byte for byte.
  const model = page.model.replace(/<\//g, "<\\/");
  const lib = (page.lib ?? "").replace(/<\/(script)/gi, "<\\/$1");
  const app = page.app.replace(/<\/(script)/gi, "<\\/$1");

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${page.css}</style>
</head>
<body>
<script type="application/json" id="model">${model}</script>
${lib === "" ? "" : `<script nonce="${nonce}">${lib}</script>`}
<script nonce="${nonce}">${app}</script>
<script nonce="${nonce}">
${page.entry ?? "crawdadRender"}(JSON.parse(document.getElementById("model").textContent));
</script>
</body>
</html>`;
}

/** A nonce with enough entropy for one frame; the content is ours either way. */
export function nonce(): string {
  const bytes = new Uint8Array(16);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = Math.floor(Math.random() * 256);
  }
  return Buffer.from(bytes).toString("base64url");
}
