// The IR renderer: the tree the table built, drawn as DOM.
//
// This file is a *target*, not an app: it walks `{text}` and `{tag, class, attrs, children}` and
// makes nodes, and it is the only place in the webview that creates an element. It is loaded as
// a prelude before the app, so each app keeps one job — the report's navigation, the trace's
// strip, the machine's panels — and none of them spells a tag.
//
// Classes and attributes come from the crate that owns the table, never from a reader's text:
// text goes in through `textContent`, so the page cannot inject markup.

interface TextNode {
  text: string;
}

interface ElementNode {
  tag: string;
  class?: string[];
  attrs?: Record<string, string>;
  children?: IR[];
}

type IR = TextNode | ElementNode;

interface Window {
  crawdadIR?: (node: IR) => Node;
}

function build(node: IR): Node {
  if ((node as TextNode).text !== undefined) {
    return document.createTextNode((node as TextNode).text);
  }
  const element = (node as ElementNode);
  const made = document.createElement(element.tag);
  for (const name of element.class ?? []) made.classList.add(name);
  for (const [name, value] of Object.entries(element.attrs ?? {})) made.setAttribute(name, value);
  for (const child of element.children ?? []) made.append(build(child));
  return made;
}

window.crawdadIR = build;
