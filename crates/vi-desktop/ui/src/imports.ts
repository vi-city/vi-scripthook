// Keeping imports pointing at their files when files and folders are renamed or moved.

/** An import's specifier, wherever one is written: `from "x"`, `import "x"`, `import("x")`. */
const SPECIFIER = /(\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])([^"'\n]+)\2/g;

/** The path to `to` from the folder `from`, both as parts: `./track/layout.js`, `../../main.js`. */
export const relative = (from: string[], to: string[]) => {
  let shared = 0;
  while (shared < from.length && shared < to.length - 1 && from[shared] === to[shared]) shared++;
  const up = from.length - shared;
  return (up === 0 ? "./" : "../".repeat(up)) + to.slice(shared).join("/");
};

const folderOf = (path: string) => path.split("/").slice(0, -1);

/** `specifier` read from the folder `from`, as a path in the place; `null` when it leaves the place. */
function resolve(from: string[], specifier: string): string | null {
  const parts = [...from];
  for (const part of specifier.split("/")) {
    if (part === "" || part === ".") continue;
    if (part !== "..") parts.push(part);
    else if (parts.pop() === undefined) return null;
  }
  return parts.join("/");
}

/** Where things went: a file's new path for its old one, `null` for one that stayed. */
export type Moved = (path: string) => string | null;

/** How the imports of a file are to change, and those that cannot follow their file. */
export type Followed = { text: string; cannot: string[] };

/**
 * `text`, the file that was at `was` and is now at `now`, with each relative import made to point where its file went,
 * and each `script:` import of a script that was renamed given its new name. `files` are the paths there were before.
 * A file may import only the files of its own script, the folder at the top that holds both, if `ofScripts`: an import
 * whose file is now in another script is left, and its new path is among `cannot`.
 */
export function followImports(
  text: string,
  was: string,
  now: string,
  files: Set<string>,
  moved: Moved,
  scripts: Map<string, string>,
  ofScripts: boolean,
): Followed {
  const [fromWas, fromNow] = [folderOf(was), folderOf(now)];
  const cannot: string[] = [];
  const followed = text.replace(SPECIFIER, (whole, before: string, quote: string, specifier: string) => {
    if (specifier.startsWith("script:")) {
      const renamed = scripts.get(specifier.slice("script:".length));
      return renamed === undefined ? whole : `${before}${quote}script:${renamed}${quote}`;
    }
    if (!specifier.startsWith("./") && !specifier.startsWith("../")) return whole;
    const file = resolve(fromWas, specifier);
    if (file === null || !files.has(file)) return whole;
    const to = moved(file) ?? file;
    if (to === file && now === was) return whole;
    if (ofScripts && to.split("/")[0] !== now.split("/")[0]) {
      cannot.push(to);
      return whole;
    }
    return `${before}${quote}${relative(fromNow, to.split("/"))}${quote}`;
  });
  return { text: followed, cannot };
}
