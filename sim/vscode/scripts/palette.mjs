// The editor's dark palette, stubbed in for a preview.
//
// A webview inherits these variables from the editor itself, which is the whole reason no
// renderer names a colour. Outside VS Code nothing publishes them, so the preview defines the
// ones the role block prefers and the page proves it follows a theme rather than a fallback.
//
// It goes in `<head>`: the apps own `<body>` and replace its children on load.

export const DARK = `:root {
  --vscode-editor-background: #1e1e1e;
  --vscode-editorWidget-background: #252526;
  --vscode-panel-border: #3c3c3c;
  --vscode-focusBorder: #0078d4;
  --vscode-editor-foreground: #d4d4d4;
  --vscode-descriptionForeground: #9d9d9d;
  --vscode-textCodeBlock-background: #2b2b2b;
  --vscode-charts-orange: #d18616;
  --vscode-charts-blue: #3794ff;
  --vscode-charts-green: #89d185;
  --vscode-charts-purple: #b180d7;
  --vscode-charts-yellow: #cca700;
}`;

export function withPalette(html, dark) {
  return dark ? html.replace("</head>", `<style>${DARK}</style>\n</head>`) : html;
}
