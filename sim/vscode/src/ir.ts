// The IR, as the host side names it.
//
// The tree is built by the crate (`views/page`) and crosses a process boundary as JSON; this is
// its TypeScript shadow, for the host code that has to walk or check one. It is a type only —
// nothing here runs inside a webview, where `ir-app.ts` owns the rendering.

export interface TextNode {
  text: string;
}

export interface ElementNode {
  tag: string;
  class?: string[];
  attrs?: Record<string, string>;
  children?: IR[];
}

export type IR = TextNode | ElementNode;

/** Every class name the tree uses, in the order it first appears. */
export function classes(node: IR, out: Set<string> = new Set()): Set<string> {
  if ((node as TextNode).text !== undefined) {
    return out;
  }
  const element = node as ElementNode;
  for (const name of element.class ?? []) out.add(name);
  for (const child of element.children ?? []) classes(child, out);
  return out;
}

/** Every value of `data-<name>` in the tree: how a target finds the parts it may change. */
export function data(node: IR, name: string, out: string[] = []): string[] {
  if ((node as TextNode).text !== undefined) {
    return out;
  }
  const element = node as ElementNode;
  const value = element.attrs?.[`data-${name}`];
  if (value !== undefined) out.push(value);
  for (const child of element.children ?? []) data(child, name, out);
  return out;
}
