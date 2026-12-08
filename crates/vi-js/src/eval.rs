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
  const compile = (source) => {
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
