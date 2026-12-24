import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
const ROOT = process.env.HOME + "/mnt/victris";
const { parseReplay, replayRuntime } = await import(ROOT + "/analysis/sim-x.mjs");
const H = replayRuntime.helpers; const T0 = Date.now();
const dir = ROOT + "/replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz")).sort().reverse();
const R = {}; for (const b of JSON.parse(readFileSync(ROOT + "/data/standings-remote/standings.json")).leaderboard) R[b.name] = b.rating;
const OURS = new Set(["field-marshal", "foot-soldier", "quarter-master", "shock-trooper", "spy-master"]);
const out = []; let nO = 0, nT = 0; let sample = null;
for (const f of files) {
  if (Date.now() - T0 > 150000) { console.log("time cut at", f); break; }
  let txt, h; try { txt = gunzipSync(readFileSync(dir + "/" + f)).toString(); h = JSON.parse(txt.slice(0, txt.indexOf("\n"))); } catch (e) { continue; }
  const cls = b => OURS.has(b.name) ? "U" : (R[b.name] ?? 0) >= 2480 ? "T" : "x"; const b1 = h.bots.find(b => b.id === 1), b2 = h.bots.find(b => b.id === 2); const c = { 1: cls(b1), 2: cls(b2) };
  if (c[1] === "x" || c[2] === "x" || (c[1] === "U" && c[2] === "U")) continue;
  const tt = c[1] === "T" && c[2] === "T"; if (tt) { if (nT++ >= 350) continue; } else if (nO++ >= 700) continue;
  let rep, sim; try { rep = parseReplay(txt); sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { continue; }
  const st = sim.states; const last = st[st.length - 1]; const L1 = last.fighters.find(x => x.id === 1), L2 = last.fighters.find(x => x.id === 2);
  const win = L1.alive && !L2.alive ? 1 : L2.alive && !L1.alive ? 2 : L1.hp > L2.hp ? 1 : L2.hp > L1.hp ? 2 : 0;
  const hits = [], ev2 = []; const hp = [];
  for (let i = 0; i < st.length; i++) {
    const s = st[i], p = st[Math.max(0, i - 1)]; hp.push([s.fighters.find(x => x.id === 1).hp, s.fighters.find(x => x.id === 2).hp]);
    for (const e of s.events ?? []) {
      if (e.kind === "hit" || e.kind === "wall_slam") { const tg = p.fighters.find(x => x.id === e.target), at = p.fighters.find(x => x.id === 3 - e.target); hits.push([s.tick, e.target, e.damage, e.kind === "wall_slam" ? "slam" : e.attack, tg.state === "stunned" ? 1 : 0, H.chebyshev(tg.pos, at.pos), (at.buffs?.power ?? 0) > p.tick ? 1 : 0]); }
      else if (e.kind === "repulse" || e.kind === "knockback" || e.kind === "stunned" || e.kind === "dash") { ev2.push([s.tick, e.kind, e.fighter ?? e.target ?? e.attacker ?? 0, e.attacker ?? 0]); if (!sample && e.kind !== "dash") sample = JSON.stringify(e); }
    }
  }
  out.push({ tt, n: [b1.name, b2.name], c: [c[1], c[2]], win, end: last.tick, hits, ev2, hp });
}
writeFileSync("combo.json", JSON.stringify(out)); console.log("games", out.length, "sample", sample, JSON.stringify(out[0].ev2.filter(e => e[1] !== "dash").slice(0, 6)));
