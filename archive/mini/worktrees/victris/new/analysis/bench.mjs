import { Game, SHIPPED_RULES, shippedMap, __step, __createMatch, __cloneState, __observe, __stateHash } from "./sim-x.mjs";
const DIRS = ["N","NE","E","SE","S","SW","W","NW"];
let r = 12345; const rnd = (n) => { r = (r * 1103515245 + 12345) & 0x7fffffff; return r % n; };
function randTurn(state, id) {
  const me = state.fighters.find(f => f.id === id), en = state.fighters.find(f => f.id !== id);
  const t = {};
  const m = rnd(10); if (m < 8) t.move = DIRS[m]; else if (m === 8) t.dash = DIRS[rnd(8)];
  const a = rnd(4);
  if (a === 0) t.attack = { name: "ranged", target: [en.pos[0], en.pos[1]] };
  else if (a === 1) t.attack = { name: "repulsor" };
  return t;
}
// 1) raw engine: step only
for (const mode of ["step", "step+clone", "step+observe x2", "step+hash"]) {
  let ticks = 0; const t0 = performance.now(); let games = 0;
  while (performance.now() - t0 < 3000) {
    let s = __createMatch(SHIPPED_RULES, shippedMap(["arena-21","columns-21","pillars-21"][games % 3]), games++);
    while (!s.result) {
      if (mode === "step+clone") s = __cloneState(s);
      if (mode === "step+observe x2") { __observe(s, 1); __observe(s, 2); }
      __step(s, { 1: randTurn(s, 1), 2: randTurn(s, 2) });
      if (mode === "step+hash") __stateHash(s);
      ticks++;
    }
  }
  const dt = (performance.now() - t0) / 1000;
  console.log(mode.padEnd(18), Math.round(ticks / dt).toLocaleString(), "ticks/s", (games / dt).toFixed(0), "games/s", "avg len", (ticks / games).toFixed(0));
}
// 2) the public Game API (full ladder path: validation, observations, replay)
{
  let ticks = 0, games = 0; const t0 = performance.now();
  while (performance.now() - t0 < 3000) {
    const g = new Game({ seed: games++ });
    while (!g.over) { const o1 = g.next(1), o2 = g.next(2);
      const pick = (o) => { const t = {}; if (o.moves.length) t.move = o.moves[rnd(o.moves.length)].dir; if (o.enemies[0] && rnd(2)) t.attack = { name: "ranged", target: o.enemies[0].pos }; return t; };
      g.step({ 1: pick(o1), 2: pick(o2) }); ticks++; }
  }
  const dt = (performance.now() - t0) / 1000;
  console.log("Game API".padEnd(18), Math.round(ticks / dt).toLocaleString(), "ticks/s", (games / dt).toFixed(0), "games/s");
}
