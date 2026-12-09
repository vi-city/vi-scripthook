use rquickjs::{Array, CatchResultExt, Ctx, Function, Value};

use crate::{meter::Timers, timers};

/// Code run on request, beside the scripts. It is the body of an async function: it may `await` and `return`. A
/// single expression needs no `return`: its value is the result.
///
/// The results are kept on the scripts' side until asked for, for the reason the waits are (`timers`).
///
/// Every run has a number, given when it is started, and its timers and its documents are its own (`timers`, `ui`):
/// a run lasts until its code has finished and no timer or document of it is left, and can be stopped by its number
/// before that, which closes its documents.
const SOURCE: &str = r#"
(() => {
  const AsyncFunction = (async () => {}).constructor;
  const finished = new Map();
  // The runs that last, by number: what each was called, and whether its code has finished.
  const runs = new Map();
  const timersOf = (id) => globalThis.__viTimers(id);
  const forget = () => {
    const over = (id) => timersOf(id).every((count) => count === 0) && globalThis.__viDocuments(id) === 0;
    for (const [id, run] of runs) if (run.done && over(id)) runs.delete(id);
  };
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
    value: (id, source, name) => {
      const run = compile(source);
      forget();
      runs.set(id, { name, done: false });
      globalThis.__viAs(id);
      // A run that was stopped is among them no longer, and what it comes to is nobody's.
      const settle = (result) => {
        const known = runs.get(id);
        if (!known) return;
        known.done = true;
        finished.set(id, result);
      };
      run().then(
        (value) => settle([true, show(value)]),
        (error) => settle([false, fail(error)]),
      );
    },
  });
  Object.defineProperty(globalThis, "__viRuns", {
    value: () => {
      forget();
      return [...runs].map(([id, run]) => [id, run.name ?? null, timersOf(id)]);
    },
  });
  Object.defineProperty(globalThis, "__viStopRun", {
    value: (id) => {
      const known = runs.delete(id);
      globalThis.__viStop(id);
      globalThis.__viCloseDocuments(id);
      finished.delete(id);
      return known;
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

/// A run that is not over.
pub struct Lasting {
  pub id: u32,
  /// What whoever started it called it.
  pub name: Option<String>,
  pub timers: Timers,
}

/// Starts `source` as the run `id`, which its result will be kept under, called `name`. `Err` is why it does not
/// compile.
pub fn start(ctx: &Ctx<'_>, id: u32, source: &str, name: Option<&str>) -> Result<(), String> {
  let start: Function<'_> = ctx.globals().get("__viEval").map_err(|error| error.to_string())?;
  start
    .call((id, source, name))
    .catch(ctx)
    .map_err(|caught| caught.to_string())
}

/// The runs whose code has not finished, or that have a timer still to come or a document open.
pub fn lasting(ctx: &Ctx<'_>) -> rquickjs::Result<Vec<Lasting>> {
  let runs: Function<'_> = ctx.globals().get("__viRuns")?;
  let runs: Vec<Array<'_>> = runs.call(())?;
  runs
    .iter()
    .map(|run| {
      Ok(Lasting {
        id: run.get(0)?,
        name: run.get(1)?,
        timers: timers::counted(&run.get(2)?)?,
      })
    })
    .collect()
}

/// Stops the run `id`: its timers go, its documents are closed, and what its code comes to after that is dropped.
/// Whether there was such a run.
pub fn stop(ctx: &Ctx<'_>, id: u32) -> rquickjs::Result<bool> {
  ctx.globals().get::<_, Function<'_>>("__viStopRun")?.call((id,))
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
