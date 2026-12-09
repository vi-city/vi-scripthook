import * as monaco from "monaco-editor";
import EditorWorker from "monaco-editor/editor/editor.worker.js?worker";
import TsWorker from "monaco-editor/language/typescript/ts.worker.js?worker";
import { conf as cssConf, language as cssGrammar } from "monaco-editor/languages/definitions/css/css.js";
import { conf as htmlConf, language as htmlGrammar } from "monaco-editor/languages/definitions/html/html.js";
import { language as javascriptGrammar } from "monaco-editor/languages/definitions/javascript/javascript.js";

import { languageOf } from "./kinds";

// A snippet is the body of an async function (`crates/vi-js/src/eval.rs`), which TypeScript's checker does not know:
// a `return` or an `await` at the top is no mistake here. Nor is one name declared in two open snippets, which the
// checker reads as one program.
const NOT_MISTAKES_IN_A_SNIPPET = [1108, 1375, 1378, 1431, 1432, 2451];

const THEME = "vi";
const FONT = '"JetBrains Mono"';
const FONT_SIZE = 13;
const GRAMMAR_WAIT_MS = 5000;
const GRAMMAR_LOOK_MS = 20;
/** How long lines another program changed stay marked. */
const FLASH_MS = 3000;

self.MonacoEnvironment = {
  getWorker: (_id, label) => (label === "javascript" || label === "typescript" ? new TsWorker() : new EditorWorker()),
};

export type Position = { line: number; column: number };

export interface Editor {
  /** Shows the snippet `name`, with `text` if it is not open yet. `null` shows none. */
  show(name: string | null, text?: string): void;
  close(name: string): void;
  rename(from: string, to: string): void;
  knows(name: string): boolean;
  /** Makes `name` known to the checker without showing it, for the files that import it. */
  know(name: string, text: string): void;
  /** Forgets the files not shown that are not among `names` any more. */
  keepOnly(names: Set<string>): void;
  /** Puts `text` in place of what the open file `name` shows: the file has changed on disk. */
  replace(name: string, text: string): void;
  /** What the file `name` holds in the editor, `null` for one it does not know. */
  text(name: string): string | null;
  /** Marks the lines `from` to `to` of the file shown, if it is `name`, for a few seconds, and scrolls to them. */
  flash(name: string, from: number, to: number): void;
  /** Whether the person is typing in the editor now: it has the focus. */
  focused(): boolean;
  /** The places scripts are in, in order, by the names their files' keys start with: `scripts`, `scripts.1`. */
  setScriptPlaces(places: string[]): void;
  /** The selection and the line it starts on, or the whole text from line one. */
  code(): { source: string; firstLine: number } | null;
  /** What is selected, when it is part of one line: what a search is likely to be for. */
  selected(): string | null;
  markError(line: number | null): void;
  /** Puts the cursor at `at` in the file shown, or selects it, and scrolls to it. */
  reveal(at: monaco.IRange | monaco.IPosition | undefined): void;
  revealLine(line: number): void;
  focus(): void;
}

export interface EditorEvents {
  changed(name: string, text: string): void;
  /** Go to a place in another file, from a definition or a usage: the file is to be shown, then `reveal`ed. */
  navigate(name: string, at: monaco.IRange | monaco.IPosition | undefined): void;
  moved(position: Position): void;
  run(): void;
  /** What the file `name` may import: `./` and `../` paths of its own script's files, and `script:<name>`. */
  importable(name: string): string[];
}

/** The start of an import's specifier, up to the cursor: `from "`, `import("`, or `import "`. */
const SPECIFIER = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])([^"'\n]*)$/;

/**
 * Resolves once the editor can be made: its font is there to be measured, and its grammar is in place.
 *
 * Monaco measures how wide a character is once and places the caret by that. Measured before the font has loaded, it
 * is the width of whatever stood in for it, and the caret then sits beside the text it belongs after.
 */
export async function editorReady(): Promise<void> {
  await Promise.all([document.fonts.load(`${FONT_SIZE}px ${FONT}`), document.fonts.load(`italic ${FONT_SIZE}px ${FONT}`)]);
  readDocuments();
  await colourCalls();
}

/**
 * RML and RCSS are RmlUi's HTML and CSS, so they are read with Monaco's grammars for those, under names of their
 * own: Monaco's checkers of HTML and CSS know the web's elements and properties, not RmlUi's, and are left out.
 */
function readDocuments(): void {
  const documents = [
    ["rml", htmlConf, htmlGrammar],
    ["rcss", cssConf, cssGrammar],
  ] as const;
  for (const [id, conf, grammar] of documents) {
    monaco.languages.register({ id });
    monaco.languages.setLanguageConfiguration(id, conf);
    monaco.languages.setMonarchTokensProvider(id, grammar);
  }
}

/**
 * Monaco's grammar for JavaScript gives every name one color. This adds one rule before its others: a name with a
 * `(` after it is a function being called.
 *
 * Monaco sets its own grammar some time after the language is first met (it fetches it then), and the one set last
 * is the one used. So the language is met here, and ours is set once Monaco's is seen to be at work.
 */
async function colourCalls(): Promise<void> {
  const call: monaco.languages.IMonarchLanguageRule = [
    /#?[a-zA-Z_$][\w$]*(?=\s*\()/,
    { cases: { "@keywords": "keyword", "@default": "function" } },
  ];
  const common = javascriptGrammar.tokenizer.common ?? [];
  const grammar = { ...javascriptGrammar, tokenizer: { ...javascriptGrammar.tokenizer, common: [call, ...common] } };
  const monacosIsSet = () => monaco.editor.tokenize("name", "javascript")[0]?.[0]?.type === "identifier.js";
  // Not for ever: were Monaco to name its tokens otherwise one day, ours is set all the same.
  for (let waited = 0; !monacosIsSet() && waited < GRAMMAR_WAIT_MS; waited += GRAMMAR_LOOK_MS) {
    await new Promise((resolve) => window.setTimeout(resolve, GRAMMAR_LOOK_MS));
  }
  monaco.languages.setMonarchTokensProvider("javascript", grammar);
}

export function createEditor(host: HTMLElement, declarations: string, events: EditorEvents): Editor {
  const javascript = monaco.typescript.javascriptDefaults;
  let scriptPlaces = ["scripts"];
  /** Tells the checker where a script is looked for: `script:racing` is `racing/main.js` or `racing.js` of a place. */
  const configure = () =>
    javascript.setCompilerOptions({
      target: monaco.typescript.ScriptTarget.ES2020,
      allowNonTsExtensions: true,
      allowJs: true,
      checkJs: true,
      // No DOM: a script has `console` and `wait`, declared with the commands.
      lib: ["es2020"],
      module: monaco.typescript.ModuleKind.ESNext,
      moduleResolution: monaco.typescript.ModuleResolutionKind.NodeJs,
      baseUrl: "file:///",
      paths: { "script:*": scriptPlaces.flatMap((place) => [`${place}/*/main.js`, `${place}/*.js`]) },
    });
  configure();
  // Every file to the checker, not the shown one alone: what a file imports is checked against the others.
  javascript.setEagerModelSync(true);
  // Only the file shown is checked, each time it is shown: what it imports may have changed while it was not.
  javascript.setDiagnosticsOptions({ diagnosticCodesToIgnore: NOT_MISTAKES_IN_A_SNIPPET, onlyVisible: true });
  javascript.addExtraLib(declarations, "file:///vi-scripthook.d.ts");

  // Monaco checks a file again when that file changes, not when a file it imports comes, goes or changes: the
  // mistake it found in an import stays. A change of its extra libraries is what has it check again without
  // starting its worker anew, as a change of the options would.
  let rechecks = 0;
  const recheck = () => {
    if (shown !== null) javascript.addExtraLib(`// ${++rechecks}`, "file:///vi-recheck.d.ts");
  };
  // The checker is given the files there are when it starts, and after that only a file it is asked about: one that
  // is not shown is never asked about, so it is given here.
  const give = (model: monaco.editor.ITextModel) =>
    monaco.typescript.getJavaScriptWorker().then(
      (worker) => worker(model.uri),
      // Refused while there is no checker yet, which is no failure: this file is among those it starts with.
      () => undefined,
    );

  monaco.editor.defineTheme(THEME, {
    base: "vs-dark",
    inherit: true,
    rules: [
      { token: "comment", foreground: "5f6673", fontStyle: "italic" },
      { token: "keyword", foreground: "b692f6" },
      { token: "string", foreground: "9ad48b" },
      { token: "number", foreground: "e5b567" },
      { token: "regexp", foreground: "9ad48b" },
      { token: "delimiter", foreground: "8c929e" },
      { token: "identifier", foreground: "e4e6eb" },
      { token: "type.identifier", foreground: "6cb6f5" },
      { token: "function", foreground: "6cb6f5" },
      { token: "tag", foreground: "6cb6f5" },
      { token: "attribute.name", foreground: "b692f6" },
      { token: "attribute.value", foreground: "9ad48b" },
    ],
    colors: {
      "editor.background": "#0f1114",
      "editor.foreground": "#e4e6eb",
      "editor.lineHighlightBackground": "#ffffff0a",
      "editor.lineHighlightBorder": "#00000000",
      "editorLineNumber.foreground": "#5b616d",
      "editorLineNumber.activeForeground": "#8c929e",
      "editorCursor.foreground": "#ec5f9f",
      "editor.selectionBackground": "#ec5f9f38",
      "editor.inactiveSelectionBackground": "#ec5f9f1f",
      "editorIndentGuide.background1": "#23262d",
      "editorWidget.background": "#1b1e24",
      "editorWidget.border": "#30343d",
      "editorSuggestWidget.background": "#1b1e24",
      "editorSuggestWidget.border": "#30343d",
      "editorSuggestWidget.selectedBackground": "#ec5f9f24",
      "editorSuggestWidget.highlightForeground": "#ec5f9f",
      "editorSuggestWidget.focusHighlightForeground": "#ec5f9f",
      "editorHoverWidget.background": "#1b1e24",
      "editorHoverWidget.border": "#30343d",
      "scrollbarSlider.background": "#ffffff14",
      "scrollbarSlider.hoverBackground": "#ffffff26",
      "editorBracketHighlight.foreground1": "#8c929e",
      "editorBracketHighlight.foreground2": "#8c929e",
      "editorBracketHighlight.foreground3": "#8c929e",
      "editorBracketHighlight.foreground4": "#8c929e",
      "editorBracketHighlight.foreground5": "#8c929e",
      "editorBracketHighlight.foreground6": "#8c929e",
      focusBorder: "#00000000",
    },
  });

  const editor = monaco.editor.create(host, {
    model: null,
    theme: THEME,
    fontFamily: `${FONT}, ui-monospace, monospace`,
    fontSize: FONT_SIZE,
    lineHeight: 22,
    tabSize: 2,
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
    automaticLayout: true,
    padding: { top: 12 },
    lineNumbersMinChars: 4,
    renderLineHighlight: "line",
    overviewRulerLanes: 0,
    stickyScroll: { enabled: false },
    suggest: { showStatusBar: true },
    fixedOverflowWidgets: true,
    bracketPairColorization: { enabled: false },
    guides: { indentation: false },
  });

  // The font comes in parts, one for each script, each fetched when its first character is shown: Cyrillic in a
  // comment brings its own. Every arrival is measured.
  document.fonts.addEventListener("loadingdone", () => monaco.editor.remeasureFonts());

  const models = new Map<string, monaco.editor.ITextModel>();

  // The completions' details (a command's parameters, its hash, how sure its name is) are shown beside the list
  // from the start, as the design has them, not only once asked for. Monaco has no option for it: its own toggle is
  // run once, the first time the list shows.
  const suggest = editor.getContribution("editor.contrib.suggestController") as
    | { widget?: { value?: { onDidShow?: (listener: () => void) => monaco.IDisposable } } }
    | null;
  const firstShow = suggest?.widget?.value?.onDidShow?.(() => {
    firstShow?.dispose();
    editor.trigger("vi", "toggleSuggestionDetails", null);
  });

  // TypeScript completes the paths of a file system, which the checker here has none of: what a file may import is
  // offered from the app's own list.
  monaco.languages.registerCompletionItemProvider("javascript", {
    triggerCharacters: ['"', "'", "/", ":", "."],
    provideCompletionItems(model, position) {
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      const typed = SPECIFIER.exec(before)?.[2];
      const name = [...models].find(([, candidate]) => candidate === model)?.[0];
      if (typed === undefined || name === undefined) return { suggestions: [] };
      const range = new monaco.Range(position.lineNumber, position.column - typed.length, position.lineNumber, position.column);
      const suggestions = events.importable(name).map((specifier, order) => ({
        label: specifier,
        kind: specifier.startsWith("script:")
          ? monaco.languages.CompletionItemKind.Module
          : monaco.languages.CompletionItemKind.File,
        detail: specifier.startsWith("script:") ? "another script" : "a file of this script",
        insertText: specifier,
        range,
        sortText: String(order).padStart(4, "0"),
      }));
      return { suggestions };
    },
  });
  const views = new Map<string, monaco.editor.ICodeEditorViewState | null>();
  let shown: string | null = null;
  const errorMark = editor.createDecorationsCollection();

  // A file's place in its folders is kept in its address, for the checker to find what it imports.
  const uri = (name: string) => monaco.Uri.parse(`file:///${name.split("/").map(encodeURIComponent).join("/")}`);
  const open = (name: string, text: string) => {
    const model = monaco.editor.createModel(text, languageOf(name), uri(name));
    model.onDidChangeContent(() => {
      errorMark.clear();
      const current = [...models].find(([, candidate]) => candidate === model);
      if (current) events.changed(current[0], model.getValue());
    });
    models.set(name, model);
    return model;
  };

  // The standalone editor goes to a place in its own file only. Another file of the app's is opened as a tab.
  monaco.editor.registerEditorOpener({
    openCodeEditor(_source, resource, at) {
      const name = resource.path.replace(/^\//, "");
      if (!models.has(name)) return false;
      events.navigate(name, at);
      return true;
    },
  });

  editor.onDidChangeCursorPosition((event) =>
    events.moved({ line: event.position.lineNumber, column: event.position.column }),
  );
  editor.addAction({
    id: "vi.run",
    label: "Run in the game",
    keybindings: [monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter],
    run: () => events.run(),
  });

  return {
    show(name, text = "") {
      if (shown) views.set(shown, editor.saveViewState());
      errorMark.clear();
      shown = name;
      if (name === null) {
        editor.setModel(null);
        return;
      }
      editor.setModel(models.get(name) ?? open(name, text));
      const view = views.get(name);
      if (view) editor.restoreViewState(view);
      editor.focus();
    },
    close(name) {
      if (shown === name) {
        editor.setModel(null);
        shown = null;
      }
      models.get(name)?.dispose();
      models.delete(name);
      views.delete(name);
      recheck();
    },
    rename(from, to) {
      const old = models.get(from);
      if (!old) return;
      // A model keeps the address it was made with, so a renamed snippet is a new model with the old text.
      const text = old.getValue();
      const view = shown === from ? editor.saveViewState() : (views.get(from) ?? null);
      const wasShown = shown === from;
      this.close(from);
      this.know(to, text);
      views.set(to, view);
      if (wasShown) this.show(to);
    },
    knows: (name) => models.has(name),
    know(name, text) {
      if (models.has(name)) return;
      const model = open(name, text);
      // The checker reads scripts alone.
      if (model.getLanguageId() === "javascript") void give(model).then(recheck);
    },
    keepOnly(names) {
      for (const name of [...models.keys()]) if (!names.has(name) && name !== shown) this.close(name);
    },
    replace(name, text) {
      const model = models.get(name);
      if (!model || model.getValue() === text) return;
      // As an edit, so that Ctrl+Z takes it back, and the cursor and the scroll of the file shown stay.
      const view = shown === name ? editor.saveViewState() : null;
      model.pushEditOperations([], [{ range: model.getFullModelRange(), text }], () => null);
      model.pushStackElement();
      if (view) editor.restoreViewState(view);
      if (shown !== name) recheck();
    },
    text: (name) => models.get(name)?.getValue() ?? null,
    flash(name, from, to) {
      const model = models.get(name);
      if (!model || shown !== name) return;
      const range = new monaco.Range(from, 1, Math.max(from, to), 1);
      const marks = model.deltaDecorations(
        [],
        [{ range, options: { isWholeLine: true, className: "changed-line", linesDecorationsClassName: "changed-bar" } }],
      );
      editor.revealLinesInCenterIfOutsideViewport(range.startLineNumber, range.endLineNumber);
      setTimeout(() => model.deltaDecorations(marks, []), FLASH_MS);
    },
    focused: () => editor.hasTextFocus(),
    setScriptPlaces(places) {
      if (places.join() === scriptPlaces.join()) return;
      scriptPlaces = places;
      configure();
    },
    code() {
      const model = editor.getModel();
      if (!model) return null;
      const selection = editor.getSelection();
      if (selection && !selection.isEmpty()) {
        return { source: model.getValueInRange(selection), firstLine: selection.startLineNumber };
      }
      return { source: model.getValue(), firstLine: 1 };
    },
    selected() {
      const selection = editor.getSelection();
      const model = editor.getModel();
      if (!model || !selection || selection.isEmpty() || selection.startLineNumber !== selection.endLineNumber) return null;
      return model.getValueInRange(selection);
    },
    markError(line) {
      const model = editor.getModel();
      if (line === null || !model || line > model.getLineCount()) {
        errorMark.clear();
        return;
      }
      errorMark.set([
        {
          range: new monaco.Range(line, 1, line, 1),
          options: { isWholeLine: true, className: "line-error", lineNumberClassName: "line-error-number" },
        },
      ]);
      editor.revealLineInCenterIfOutsideViewport(line);
    },
    reveal(at) {
      if (!at) return;
      if ("startLineNumber" in at) {
        editor.setSelection(at);
        editor.revealRangeInCenterIfOutsideViewport(at);
      } else {
        editor.setPosition(at);
        editor.revealPositionInCenterIfOutsideViewport(at);
      }
      editor.focus();
    },
    revealLine(line) {
      editor.revealLineInCenter(line);
      editor.setPosition({ lineNumber: line, column: 1 });
      editor.focus();
    },
    focus: () => editor.focus(),
  };
}
