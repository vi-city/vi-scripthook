use rquickjs::{CatchResultExt, Ctx, Function, Value};

/// Code run on request, beside the scripts. It is the body of an async function: it may `await` and `return`. A
/// single expression needs no `return`: its value is the result.
///
/// The results are kept on the scripts' side until asked for, for the reason the waits are (`timers`).
const SOURCE: &str = r#"
(() => {
  const AsyncFunction = (async () => {}).constructor;
  const finished = new Map();
  let last = 0;
  const show = (value) => {
    const json = JSON.stringify(value, (_, part) => (typeof part === "bigint" ? `${part}n` : part), 2);
    return json === undefined ? String(value) : json;
  };
  const fail = (error) => (error instanceof Error ? `${error}\n${error.stack ?? ""}`.trimEnd() : `threw ${show(error)}`);
  // A function body has no static `import`: each one is made the `await import(...)` it stands for, on its own line,
  // so that the lines of an error stay those of the code as written.
  const IMPORT = /^([ \t]*)import\s+(?:(["'][^"'\n]+["'])|(.+?)\s+from\s+(["'][^"'\n]+["']))[ \t]*;?[ \t]*$/gm;
  const bindings = (clause) => {
    const named = /\{([^}]*)\}/.exec(clause);
    const rest = clause.replace(/\{[^}]*\}/, "").split(",").map((part) => part.trim()).filter(Boolean);
    const parts = [];
    let all = null;
    for (const part of rest) {
      const star = /^\*\s+as\s+([\w$]+)$/.exec(part);
      if (star) all = star[1];
      else parts.push(`default: ${part}`);
    }
    if (named) {
      for (const name of named[1].split(",").map((part) => part.trim()).filter(Boolean)) {
        const renamed = /^([\w$]+)\s+as\s+([\w$]+)$/.exec(name);
        parts.push(renamed ? `${renamed[1]}: ${renamed[2]}` : name);
      }
    }
    return { all, parts };
  };
  const dynamicImports = (source) =>
    source.replace(IMPORT, (_, indent, bare, clause, from) => {
      if (bare) return `${indent}await import(${bare});`;
      const { all, parts } = bindings(clause);
      const module = `await import(${from})`;
      if (all && parts.length === 0) return `${indent}const ${all} = ${module};`;
      if (all) return `${indent}const ${all} = ${module}; const { ${parts.join(", ")} } = ${all};`;
      return `${indent}const { ${parts.join(", ")} } = ${module};`;
    });
  const compile = (written) => {
    const source = dynamicImports(written);
    try {
      return new AsyncFunction(`return (${source}\n)`);
    } catch {
      return new AsyncFunction(source);
    }
  };
  Object.defineProperty(globalThis, "__viEval", {
    value: (source) => {
      const run = compile(source);
      const id = ++last;
      run().then(
        (value) => finished.set(id, [true, show(value)]),
        (error) => finished.set(id, [false, fail(error)]),
      );
      return id;
    },
  });
  Object.defineProperty(globalThis, "__viEvalResult", {
    value: (id) => {
      const result = finished.get(id);
      finished.delete(id);
      return result;
    },
  });
})();
"#;

pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.eval(SOURCE)
}

/// Starts `source` and returns the number its result will be kept under. `Err` is why it does not compile.
pub fn start(ctx: &Ctx<'_>, source: &str) -> Result<u32, String> {
  let start: Function<'_> = ctx.globals().get("__viEval").map_err(|error| error.to_string())?;
  start.call((source,)).catch(ctx).map_err(|caught| caught.to_string())
}

/// What the code started under `id` came to: its value as text, or what it threw. `None` while it is still running,
/// and once the result has been taken.
pub fn result(ctx: &Ctx<'_>, id: u32) -> Option<Result<String, String>> {
  let take: Function<'_> = ctx.globals().get("__viEvalResult").ok()?;
  // `undefined` while there is no result, which is no array.
  let outcome = take.call::<_, Value<'_>>((id,)).ok()?.into_array()?;
  let (finished, text) = (outcome.get::<bool>(0).ok()?, outcome.get::<String>(1).ok()?);
  Some(if finished { Ok(text) } else { Err(text) })
}
