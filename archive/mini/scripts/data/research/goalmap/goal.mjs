import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
const ROOT = process.env.HOME + "/mnt/victris";
const { parseReplay, replayRuntime } = await import(ROOT + "/analysis/sim-x.mjs");
const H = replayRuntime.helpers; const T0 = Date.now();
const dir = ROOT + "/replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz")).sort().reverse();
const R = {}; for (const b of JSON.parse(readFileSync(ROOT + "/data/standings-remote/standings.json")).leaderboard) R[b.name] = b.rating;
const OURS = new Set(["field-marshal", "foot-soldier", "quarter-master", "shock-trooper", "spy-master"]);
const out = []; let nO = 0, nT = 0;
for (const f of files) {
  if (Date.now() - T0 > 150000) { console.log("time cut at", f); break; }
  let txt, h; try { txt = gunzipSync(readFileSync(dir + "/" + f)).toString(); h = JSON.parse(txt.slice(0, txt.indexOf("\n"))); } catch (e) { continue; }
  const cls = b => OURS.has(b.name) ? "U" : (R[b.name] ?? 0) >= 2480 ? "T" : "x"; const b1 = h.bots.find(b => b.id === 1), b2 = h.bots.find(b => b.id === 2); const c = { 1: cls(b1), 2: cls(b2) };
  if (c[1] === "x" || c[2] === "x" || (c[1] === "U" && c[2] === "U")) continue;
  const tt = c[1] === "T" && c[2] === "T"; if (tt) { if (nT++ >= 350) continue; } else if (nO++ >= 700) continue;
  let rep, sim; try { rep = parseReplay(txt); sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { continue; }
  const st = sim.states; const last = st[st.length - 1]; const L1 = last.fighters.find(x => x.id === 1), L2 = last.fighters.find(x => x.id === 2);
  const win = L1.alive && !L2.alive ? 1 : L2.alive && !L1.alive ? 2 : L1.hp > L2.hp ? 1 : L2.hp > L1.hp ? 2 : 0;
  const pads = st[0].pickups.map(p => [p.pos[0], p.pos[1], p.kind === "power" ? 1 : 0]); const T = [], picks = [];
  for (const s of st) {
    const a = s.fighters.find(x => x.id === 1), b = s.fighters.find(x => x.id === 2); let m = 0; s.pickups.forEach((p, i) => { if (p.available) m |= 1 << i; });
    T.push([a.pos[0], a.pos[1], b.pos[0], b.pos[1], a.hp, b.hp, (a.buffs?.power ?? 0) > s.tick ? 1 : 0, (b.buffs?.power ?? 0) > s.tick ? 1 : 0, H.canSee(s, a, b.pos) ? 1 : 0, m, a.state === "stunned" ? 1 : 0, b.state === "stunned" ? 1 : 0]);
    for (const e of s.events ?? []) if (e.kind === "pickup") picks.push([s.tick, e.fighter, e.pickup === "power" ? 1 : 0, pads.findIndex(p => p[0] === e.pos[0] && p[1] === e.pos[1])]);
  }
  out.push({ tt, n: [b1.name, b2.name], c: [c[1], c[2]], map: typeof h.map === "string" ? h.map : (h.map?.name ?? h.map?.id ?? "?"), win, end: last.tick, pads, T, picks, t0: st[0].tick });
}
writeFileSync("goal.json", JSON.stringify(out)); console.log("games", out.length, nO, nT, "maps", [...new Set(out.map(g => g.map))], "pads", JSON.stringify(out[0].pads), "first tick", out[0].t0);
