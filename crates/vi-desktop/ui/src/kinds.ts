// What a file is, told by its name: how the tree and the tabs draw it, what the status bar calls it, and which
// language the editor reads it in. Whether it is text at all is the Rust half's to say, when it is read.

import type { IconName } from "./dom";

export type Kind = "code" | "markup" | "style" | "text" | "font" | "picture" | "other";

/** The languages the editor has a grammar for here: the ids `editor.ts` sets up, and Monaco's own two. */
export type Language = "javascript" | "rml" | "rcss" | "markdown" | "plaintext";

const KINDS: Record<string, Kind> = {
  js: "code",
  rml: "markup",
  html: "markup",
  xml: "markup",
  rcss: "style",
  css: "style",
  txt: "text",
  md: "text",
  json: "text",
  toml: "text",
  ini: "text",
  ttf: "font",
  otf: "font",
  tga: "picture",
  png: "picture",
  jpg: "picture",
};

/** A name's ending, in lower case, without its dot: none for a name that has none. */
const ending = (name: string) => {
  const base = name.slice(name.lastIndexOf("/") + 1);
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : "";
};

export const kindOf = (name: string): Kind => KINDS[ending(name)] ?? "other";

/** A file the game runs, or a script imports: the only kind that is run, checked and followed by its imports. */
export const isCode = (name: string) => kindOf(name) === "code";

const GLYPHS: Record<Kind, IconName> = {
  code: "file",
  markup: "markup",
  style: "style",
  text: "text",
  font: "font",
  picture: "picture",
  other: "blank",
};
export const glyphOf = (name: string): IconName => GLYPHS[kindOf(name)];

export function languageOf(name: string): Language {
  const kind = kindOf(name);
  if (kind === "code") return "javascript";
  if (kind === "markup") return "rml";
  if (kind === "style") return "rcss";
  return ending(name) === "md" ? "markdown" : "plaintext";
}

const LABELS: Record<Kind, string> = {
  code: "JavaScript",
  markup: "RML",
  style: "RCSS",
  text: "Text",
  font: "Font",
  picture: "Picture",
  other: "File",
};
/** What the status bar calls the file. */
export const labelOf = (name: string) => (ending(name) === "md" ? "Markdown" : LABELS[kindOf(name)]);

/** A file's size as a person reads it. */
export function sized(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1 << 20) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1 << 20)).toFixed(1)} MB`;
}

/** `typed`, with `.js` after it if the person gave the name no ending: most files made here are scripts. */
export function withEnding(typed: string): string {
  const name = typed.trim().replace(/\\/g, "/");
  return name === "" || ending(name) !== "" ? name : `${name}.js`;
}

/** Where a file's name stops and its ending begins, for a rename to select the name alone. */
export const stemLength = (name: string) => name.length - (ending(name) === "" ? 0 : ending(name).length + 1);
