import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
const ROOT = process.env.HOME + "/mnt/victris";
const { parseReplay, replayRuntime } = await import(ROOT + "/analysis/sim-x.mjs");
const H = replayRuntime.helpers;
const dir = ROOT + "/replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz")).sort().reverse();
const R = {}; for (const b of JSON.parse(readFileSync(ROOT + "/data/standings-remote/standings.json")).leaderboard) R[b.name] = b.rating;
const OURS = new Set(["field-marshal", "foot-soldier", "quarter-master", "shock-trooper", "spy-master"]);
import { existsSync } from "node:fs";
const T0 = Date.now(); const stt = existsSync("phase2.idx") ? JSON.parse(readFileSync("phase2.idx")) : { i: 0, nO: 0, nT: 0, part: 0 };
const out = []; let nO = stt.nO, nT = stt.nT; let fi = stt.i; let done = true;
for (; fi < files.length; fi++) { const f = files[fi]; if (Date.now() - T0 > 140000) { done = false; break; }
  let txt, h; try { txt = gunzipSync(readFileSync(dir + "/" + f)).toString(); h = JSON.parse(txt.slice(0, txt.indexOf("\n"))); } catch (e) { continue; }
  const cls = b => OURS.has(b.name) ? "U" : (R[b.name] ?? 0) >= 2480 ? "T" : "x"; const b1 = h.bots.find(b => b.id === 1), b2 = h.bots.find(b => b.id === 2); const c = { 1: cls(b1), 2: cls(b2) };
  if (c[1] === "x" || c[2] === "x" || (c[1] === "U" && c[2] === "U")) continue;
  const tt = c[1] === "T" && c[2] === "T"; if (tt) { if (nT++ >= 350) continue; } else if (nO++ >= 700) continue;
  let rep, sim; try { rep = parseReplay(txt); sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { continue; }
  const st = sim.states; const last = st[st.length - 1]; const L1 = last.fighters.find(x => x.id === 1), L2 = last.fighters.find(x => x.id === 2);
  const win = L1.alive && !L2.alive ? 1 : L2.alive && !L1.alive ? 2 : L1.hp > L2.hp ? 1 : L2.hp > L1.hp ? 2 : 0;
  for (const me of tt ? [1, 2] : [c[1] === "U" ? 1 : 2]) {
    const op = 3 - me; const T = []; const picks = [];
    for (let i = 1; i < st.length; i++) {
      const p = st[i - 1], s = st[i]; const a0 = p.fighters.find(x => x.id === me), b0 = p.fighters.find(x => x.id === op), a1 = s.fighters.find(x => x.id === me), b1 = s.fighters.find(x => x.id === op);
      const ba = (a0.buffs?.power ?? 0) > p.tick ? 1 : 0, bb = (b0.buffs?.power ?? 0) > p.tick ? 1 : 0; const k = ba * 2 + bb;
      let dealt = 0, taken = 0, hd = 0, ht = 0, sa = 0, sb = 0;
      for (const e of s.events ?? []) { if (e.kind === "hit" || e.kind === "wall_slam") { if (e.target === op) { dealt += e.damage; hd++; } else { taken += e.damage; ht++; } } else if (e.kind === "projectile_spawn" || e.kind === "area_spawn") { const o = e.owner ?? e.fighter ?? e.attacker; if (o === me) sa++; else if (o === op) sb++; } else if (e.kind === "pickup") picks.push([s.tick, e.fighter === me ? 0 : 1, e.pickup]); }
      const d0 = H.chebyshev(a0.pos, b0.pos); const da = H.chebyshev(a1.pos, b0.pos) - d0, db = H.chebyshev(b1.pos, a0.pos) - d0;
      T.push([k, d0, H.canSee(p, a0, b0.pos) ? 1 : 0, dealt, taken, hd, ht, sa, sb, Math.sign(da), Math.sign(db), a0.hp, b0.hp, (a0.cooldowns?.dash ?? 0) <= 0 ? 1 : 0, (b0.cooldowns?.dash ?? 0) <= 0 ? 1 : 0]);
    }
    out.push({ tt, me: (me === 1 ? b1 : b2).name, op: (me === 1 ? b2 : b1).name, map: h.map?.name ?? h.map, won: win === me ? 1 : win === 0 ? 0.5 : 0, end: last.tick, T, picks });
  }
}
writeFileSync(`phase2.part${stt.part}.json`, JSON.stringify(out)); writeFileSync("phase2.idx", JSON.stringify({ i: fi, nO, nT, part: stt.part + 1 })); console.log(done ? "DONE" : "more", "file", fi, "of", files.length, "rows", out.length, nO, nT);
