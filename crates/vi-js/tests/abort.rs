use std::time::{Duration, Instant};

use vi_js::Engine;

fn engine() -> Engine {
  Engine::new(Duration::from_millis(200)).expect("the engine starts")
}

/// What the code comes to at once, as one line of JSON.
fn run(engine: &Engine, source: &str) -> String {
  let id = engine.eval(source, None, Instant::now()).expect("the code compiles");
  let value = engine.eval_result(id).expect("it finished at once");
  value.expect("it does not throw").replace(['\n', ' '], "")
}

#[test]
fn a_controller_aborts_its_signal_once_and_tells_the_listeners_in_their_order() {
  let engine = engine();
  let source = r#"
    const controller = new AbortController();
    const { signal } = controller;
    const told = [];
    signal.addEventListener("abort", function (event) {
      told.push(["first", this === signal, event.type, event.target === signal]);
    });
    signal.onabort = () => told.push("handler");
    const second = () => told.push("second");
    signal.addEventListener("abort", second);
    signal.addEventListener("abort", second);
    const before = [signal.aborted, signal.reason === undefined, controller.signal === signal];
    controller.abort("stop");
    controller.abort("again");
    signal.addEventListener("abort", () => told.push("late"));
    return { before, aborted: signal.aborted, reason: signal.reason, told };
  "#;
  assert_eq!(
    run(&engine, source),
    r#"{"before":[false,true,true],"aborted":true,"reason":"stop","told":[["first",true,"abort",true],"handler","second"]}"#
  );
}

#[test]
fn an_abort_without_a_reason_gives_an_abort_error_that_the_signal_throws() {
  let engine = engine();
  let source = r#"
    const controller = new AbortController();
    controller.signal.throwIfAborted();
    controller.abort();
    const { reason } = controller.signal;
    let thrown;
    try { controller.signal.throwIfAborted(); } catch (error) { thrown = error; }
    return [reason instanceof DOMException, reason instanceof Error, reason.name, thrown === reason];
  "#;
  assert_eq!(run(&engine, source), r#"[true,true,"AbortError",true]"#);
}

#[test]
fn a_listener_that_throws_or_is_removed_harms_no_other() {
  let engine = engine();
  let source = r#"
    const controller = new AbortController();
    const { signal } = controller;
    const told = [];
    const removed = () => told.push("removed");
    const dropped = () => told.push("dropped");
    signal.addEventListener("abort", removed);
    signal.removeEventListener("abort", removed);
    signal.addEventListener("abort", () => { signal.removeEventListener("abort", dropped); throw new Error("boom"); });
    signal.addEventListener("abort", dropped);
    signal.addEventListener("abort", () => told.push("told"));
    signal.onabort = () => told.push("replaced");
    signal.onabort = null;
    let refused = false;
    try { signal.addEventListener("abort", "told.push(1)"); } catch (error) { refused = error instanceof TypeError; }
    controller.abort();
    return { told, refused };
  "#;
  assert_eq!(run(&engine, source), r#"{"told":["told"],"refused":true}"#);
}

#[test]
fn a_signal_is_made_aborted_or_follows_others_and_is_not_made_with_new() {
  let engine = engine();
  let source = r#"
    const first = new AbortController();
    const second = new AbortController();
    const any = AbortSignal.any([first.signal, second.signal]);
    const nested = AbortSignal.any([any]);
    const order = [];
    second.signal.addEventListener("abort", () => order.push(["source", any.aborted, nested.aborted]));
    any.addEventListener("abort", () => order.push("any"));
    nested.addEventListener("abort", () => order.push("nested"));
    second.abort("second");
    first.abort("first");
    let refused = false;
    try { new AbortSignal(); } catch (error) { refused = error instanceof TypeError; }
    let foreign = false;
    try { AbortSignal.any([{ aborted: true }]); } catch (error) { foreign = error instanceof TypeError; }
    return {
      order,
      reasons: [any.reason, nested.reason],
      made: [AbortSignal.abort("made").reason, AbortSignal.abort().reason.name],
      already: AbortSignal.any([new AbortController().signal, any]).reason,
      refused,
      foreign,
    };
  "#;
  assert_eq!(
    run(&engine, source),
    r#"{"order":[["source",true,true],"any","nested"],"reasons":["second","second"],"made":["made","AbortError"],"already":"second","refused":true,"foreign":true}"#
  );
}

#[test]
fn a_signal_with_a_timeout_aborts_in_the_first_tick_after_it() {
  let engine = engine();
  let start = Instant::now();
  let source = r#"
    const signal = AbortSignal.timeout(100);
    const early = signal.aborted;
    await new Promise((resolve) => signal.addEventListener("abort", resolve));
    return [early, signal.aborted, signal.reason instanceof DOMException, signal.reason.name];
  "#;
  let id = engine.eval(source, None, start).expect("the code compiles");
  engine.tick(start + Duration::from_millis(50));
  assert_eq!(engine.eval_result(id), None);
  engine.tick(start + Duration::from_millis(150));
  let value = engine.eval_result(id).expect("it finished").expect("it does not throw");
  assert_eq!(value.replace(['\n', ' '], ""), r#"[false,true,true,"TimeoutError"]"#);
}

#[test]
fn a_script_has_them_too() {
  let engine = engine();
  let script = r#"
    const controller = new AbortController();
    controller.abort();
    if (!controller.signal.aborted || !(controller.signal instanceof AbortSignal)) throw new Error("not aborted");
  "#;
  engine
    .run("abort.js", script, Instant::now())
    .expect("the script loads");
}
