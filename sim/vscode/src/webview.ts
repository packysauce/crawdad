// The webview document around a generated fragment.
//
// The page the SoC crate writes is already a fragment: a <style> block, a <div id="pg">, a
// <script>. A webview wants exactly that, plus three things a bare file does not need —
// a content-security-policy, a nonce on the inline script, and the editor's own colours.
// This function is the whole port, and it is pure so `scripts/preview.mjs` can run it.

/**
 * Wrap the report fragment for a webview.
 *
 * @param fragment the generated page, already containing `<style>`, markup and `<script>`
 * @param nonce    a per-render token; the fragment's inline script is allowed by it
 */
export function webviewDocument(fragment: string, nonce: string): string {
  // Styles are cosmetic and the page also sets a few from script, so `unsafe-inline` is right
  // for them. A nonce in `style-src` would silently switch `unsafe-inline` off and block every
  // style the report applies at runtime. Scripts get the nonce instead.
  const csp = [
    "default-src 'none'",
    "style-src 'unsafe-inline'",
    `script-src 'nonce-${nonce}'`,
  ].join("; ");

  // The editor publishes its palette as CSS variables on the document element; the report's
  // own style block prefers them and falls back to the browser defaults.
  const scripted = fragment.replace("<script>", `<script nonce="${nonce}">`);

  // Host-side behaviour, kept out of the page so the browser report has no notion of a host.
  // `acquireVsCodeApi` is the only channel back to the extension and may be called once, so it
  // happens here, guarded: in a plain browser the report still runs, just without the host.
  const host = `<script nonce="${nonce}">
const host = typeof acquireVsCodeApi === "function" ? acquireVsCodeApi() : undefined;
addEventListener("keydown", (event) => {
  if (host && event.key === "r" && !event.metaKey && !event.ctrlKey) {
    host.postMessage("refresh");
  }
});
</script>`;

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>body { margin: 0; color: var(--vscode-editor-foreground); background: var(--vscode-editor-background); }</style>
</head>
<body>
${scripted}
${host}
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
