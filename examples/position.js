// Logs the game's clock and where the player stands, once a second.
while (true) {
  const { clock, entity, player } = natives;
  const time = [clock.getClockHours(), clock.getClockMinutes(), clock.getClockSeconds()];
  const ped = player.playerPedId();
  const at = ped ? entity.getEntityCoords(ped, true) : null;
  const where = at ? [at.x, at.y, at.z].map((lane) => lane.toFixed(2)).join(" ") : "nowhere";
  console.log(`clock ${time.map((part) => String(part).padStart(2, "0")).join(":")}`, `player ${ped}`, `at ${where}`);
  await wait(1000);
}
