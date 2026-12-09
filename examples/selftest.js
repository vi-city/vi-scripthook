// Checks the script engine and a handful of commands against the running game. It only reads: nothing in the game
// is changed. The results go to vi_scripthook.log, one line a check and a summary at the end.

let passed = 0;
let failed = 0;

function report(name, ok, detail) {
  ok ? passed++ : failed++;
  console[ok ? "log" : "error"](`${ok ? "PASS" : "FAIL"} ${name}${detail === undefined ? "" : `: ${detail}`}`);
}

// A check passes when `run` returns true, or an expectation that holds. An expectation's value is shown either way.
function check(name, run) {
  try {
    const result = run();
    const expectation = typeof result === "object" ? result : { ok: result === true };
    report(name, expectation.ok, "value" in expectation ? show(expectation.value) : undefined);
  } catch (error) {
    report(name, false, `threw ${error}`);
  }
}

function show(value) {
  return JSON.stringify(value, (_, part) => (typeof part === "bigint" ? `0x${part.toString(16)}` : part));
}

const expect = (ok, value) => ({ ok, value });

const between = (value, low, high) => typeof value === "number" && value >= low && value <= high;
const isVector = (value) => [value.x, value.y, value.z].every(Number.isFinite);
const throwsTypeError = (call) => {
  try {
    call();
  } catch (error) {
    return error instanceof TypeError;
  }
  return false;
};

// While a save loads, the game has a player ped that it then replaces, and frames pass without a turn for scripts.
// The checks start once the same player has existed for two seconds.
console.log("selftest: waiting for the world");
let ped = null;
for (let steady = 0; steady < 20; steady++) {
  const now = natives.getLocalPlayerPed();
  if (now !== ped || !now || !natives.doesEntityExist(now)) steady = 0;
  ped = now;
  await wait(100);
}

// The engine and the tick.
{
  const frame = natives.getFrameCount();
  await wait(0);
  check("wait(0) resumes in a later frame", () => expect(natives.getFrameCount() > frame, natives.getFrameCount() - frame));

  const turns = 30;
  const before = natives.getFrameCount();
  for (let turn = 0; turn < turns; turn++) await wait(0);
  const frames = natives.getFrameCount() - before;
  check("a script has one turn a frame", () => expect(frames === turns, `${turns} turns in ${frames} frames`));

  const timer = natives.getGameTimer();
  const started = Date.now();
  await wait(500);
  const real = Date.now() - started;
  check("wait(500) takes at least half a second", () => expect(real >= 500, `${real} ms`));
  check("the game timer runs", () => expect(natives.getGameTimer() > timer, `${natives.getGameTimer() - timer} ms`));
  check("the frame time is a fraction of a second", () => expect(between(natives.getFrameTime(), 0.0001, 1), natives.getFrameTime()));
}

// Numbers out.
check("the clock is a time of day", () => {
  const time = [natives.getClockHours(), natives.getClockMinutes(), natives.getClockSeconds()];
  return expect(between(time[0], 0, 23) && between(time[1], 0, 59) && between(time[2], 0, 59), time.join(":"));
});

// Entities in, values of every kind out.
check("the player is an entity handle", () => expect(/^[0-9A-F]{32}$/.test(ped), ped));
check("the player exists", () => natives.doesEntityExist(ped) === true);
check("no entity does not exist", () => natives.doesEntityExist(null) === false);
check("the same handle comes back each time", () => natives.getLocalPlayerPed() === ped);

const at = natives.getEntityCoords(ped, true);
check("the player is somewhere", () => expect(isVector(at), at));
check("the player has health", () => expect(Number.isInteger(natives.getEntityHealth(ped)), natives.getEntityHealth(ped)));
check("the player is alive", () => natives.isEntityMissingOrDead(ped) === false);
check("the player faces a direction, in radians", () => {
  const heading = natives.getEntityHeadingRadians(ped);
  return expect(between(heading, -2 * Math.PI, 2 * Math.PI), heading);
});

// A 64-bit value out and back in, and vectors written through pointers.
const model = natives.getEntityModelId(ped);
check("the player's model is a 64-bit hash", () => expect(typeof model === "bigint" && model !== 0n, model));
check("the model has dimensions", () => {
  const [minimum, maximum] = natives.getModelDimensions(model);
  const ordered = minimum.x < maximum.x && minimum.y < maximum.y && minimum.z < maximum.z;
  return expect(isVector(minimum) && isVector(maximum) && ordered, { minimum, maximum });
});

// A string in.
check("a string is hashed", () => {
  const hash = natives.getHashKey("adder");
  return expect(Number.isInteger(hash) && hash !== 0 && hash === natives.getHashKey("adder"), `0x${hash.toString(16)}`);
});
check("different strings hash differently", () => natives.getHashKey("adder") !== natives.getHashKey("zentorno"));

// A result together with values written through pointers.
check("the water height comes with whether there is water", () => {
  const [found, height] = natives.getWaterHeight(at);
  return expect(typeof found === "boolean" && Number.isFinite(height), { found, height });
});
check("a water probe says what it met", () => {
  const [met, height] = natives.testVerticalProbeAgainstAllWater(at, 0);
  return expect(between(met, 0, 2) && Number.isFinite(height), { met, height });
});
check("the weather is two types and a blend", () => {
  const [from, to, blend] = natives.getCurrWeatherState();
  return expect(Number.isInteger(from) && Number.isInteger(to) && between(blend, 0, 1), { from, to, blend });
});

// Calls the engine refuses before the game is asked.
check("a wrong type is a TypeError", () => throwsTypeError(() => natives.getEntityCoords(ped, "yes")));
check("a missing argument is a TypeError", () => throwsTypeError(() => natives.getEntityCoords(ped)));
check("an argument too many is a TypeError", () => throwsTypeError(() => natives.getClockHours(1)));
// Its parameter is a raw pointer, which a script has no way to make.
check("a raw pointer is a TypeError", () => throwsTypeError(() => natives.applyLinkedEntriesForDescriptor(0n)));

console[failed ? "error" : "log"](`selftest: ${passed} passed, ${failed} failed`);
