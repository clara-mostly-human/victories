// Per-bot behaviour + timing from replays, using the official engine to rebuild full states.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { parseReplay, replayRuntime } from "./sim-x.mjs";
const H = replayRuntime.helpers;
const dir = "../replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz"));
const B = {}; // per bot name
const bot = (n) => B[n] ??= { games: 0, wins: 0, ticks: 0, ms: [], msVis: [], msFog: [], move: 0, dash: 0, canMove: 0, att: { ranged: 0, frostburst: 0, repulsor: 0 }, idle: 0,
  rangedAim: { enemy: 0, adjacent: 0, near2: 0, other: 0, noLos: 0 }, rangedDist: [], dist: [], distVis: 0, visTicks: 0, lens: [], rangedReadyVis: 0, rangedFiredReadyVis: 0, repAdj: 0, repReadyAdj: 0, reasons: {}, first: [] };
let bad = 0, n = 0; const games = [];
for (const f of files) {
  let rep; try { rep = parseReplay(gunzipSync(readFileSync(`${dir}/${f}`)).toString()); } catch (e) { bad++; continue; }
  let sim; try { sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { bad++; continue; }
  n++;
  const names = {}; for (const b of rep.header.bots) names[b.id] = b.name;
  const states = sim.states; const ticks = rep.ticks;
  const res = rep.result;
  games.push({ id: f.slice(0, -9), names, len: ticks.length, winner: res?.winner, reason: res?.reason, map: rep.header.map });
  for (const id of [1, 2]) { const b = bot(names[id]); b.games++; if (res?.winner === id) b.wins++; b.lens.push(ticks.length); b.reasons[res?.reason] = (b.reasons[res?.reason] ?? 0) + 1; }
  for (let i = 0; i < ticks.length; i++) {
    const s = states[i]; if (!s) break; const t = ticks[i];
    for (const id of [1, 2]) {
      const me = s.fighters.find(x => x.id === id), en = s.fighters.find(x => x.id !== id); if (!me?.alive || !en?.alive) continue;
      const b = bot(names[id]); const turn = t.turns[id] ?? {}; b.ticks++;
      const vis = H.canSee(s, me, en.pos); const d = H.chebyshev(me.pos, en.pos);
      if (typeof turn.ms === "number") { b.ms.push(turn.ms); (vis ? b.msVis : b.msFog).push(turn.ms); }
      b.dist.push(d); if (vis) { b.visTicks++; b.distVis += d; }
      if (me.cooldowns.move === 0 && me.state === "idle") b.canMove++;
      if (turn.move) b.move++; if (turn.dash) b.dash++;
      if (!turn.move && !turn.dash && !turn.attack) b.idle++;
      if (vis && me.cooldowns.ranged === 0 && me.state !== "stunned") { b.rangedReadyVis++; if (turn.attack?.name === "ranged") b.rangedFiredReadyVis++; }
      if (d <= 1 && me.cooldowns.repulsor === 0 && me.state !== "stunned") { b.repReadyAdj++; if (turn.attack?.name === "repulsor") b.repAdj++; }
      if (turn.attack) {
        const a = turn.attack; if (b.att[a.name] !== undefined) b.att[a.name]++;
        if (a.name === "ranged" && a.target) {
          const dt = H.chebyshev(a.target, en.pos);
          if (!vis) b.rangedAim.noLos++; else if (dt === 0) b.rangedAim.enemy++; else if (dt === 1) b.rangedAim.adjacent++; else if (dt === 2) b.rangedAim.near2++; else b.rangedAim.other++;
          b.rangedDist.push(d);
        }
      }
      if (i < 24) (b.first[i] ??= {})[turn.move ?? turn.dash ? (turn.move ? "m" : "d") : "-"] = ((b.first[i] ??= {})[turn.move ? "m" : turn.dash ? "d" : "-"] ?? 0) + 1;
    }
  }
}
const q = (a, p) => { if (!a.length) return null; const s = [...a].sort((x, y) => x - y); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; };
const mean = (a) => a.length ? Math.round(a.reduce((x, y) => x + y, 0) / a.length) : null;
const out = Object.entries(B).filter(([, b]) => b.games >= 15).sort((a, b) => b[1].wins / b[1].games - a[1].wins / a[1].games).map(([name, b]) => ({
  name, games: b.games, win: +(b.wins / b.games).toFixed(2), medLen: q(b.lens, .5), p90Len: q(b.lens, .9),
  ms: { mean: mean(b.ms), p10: q(b.ms, .1), p50: q(b.ms, .5), p90: q(b.ms, .9), p99: q(b.ms, .99), max: q(b.ms, 1), vis: mean(b.msVis), fog: mean(b.msFog) },
  movePct: +(b.move / b.ticks).toFixed(2), moveWhenAble: +(b.move / Math.max(1, b.canMove)).toFixed(2), dashPer100: +(100 * b.dash / b.ticks).toFixed(1), idlePct: +(b.idle / b.ticks).toFixed(2),
  att100: Object.fromEntries(Object.entries(b.att).map(([k, v]) => [k, +(100 * v / b.ticks).toFixed(1)])),
  rangedAim: b.rangedAim, rangedDistMed: q(b.rangedDist, .5), rangedDistP10: q(b.rangedDist, .1), rangedDistP90: q(b.rangedDist, .9),
  fireWhenReadyVis: +(b.rangedFiredReadyVis / Math.max(1, b.rangedReadyVis)).toFixed(2), repWhenAdjReady: +(b.repAdj / Math.max(1, b.repReadyAdj)).toFixed(2),
  visPct: +(b.visTicks / b.ticks).toFixed(2), distVis: +(b.distVis / Math.max(1, b.visTicks)).toFixed(1), distMed: q(b.dist, .5), reasons: b.reasons,
}));
writeFileSync("../replays/ladder-data/rep-summary.json", JSON.stringify({ n, bad, bots: out, games }));
console.log("../replays/corpus", n, "bad", bad);
for (const o of out) console.log(JSON.stringify(o));
