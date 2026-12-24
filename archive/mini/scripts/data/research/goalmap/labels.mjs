// Per-position goal labels for the move model. Read-only on the repo; writes labels.csv in the current directory.
// Usage: node labels.mjs [maxGamesVsUs=700] [maxTopVsTop=350]
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
const ROOT = process.env.VICTRIS_ROOT ?? (process.env.HOME + "/mnt/victris");
const { parseReplay, replayRuntime } = await import(ROOT + "/analysis/sim-x.mjs");
const H = replayRuntime.helpers; const T0 = Date.now();
const MAXO = +(process.argv[2] ?? 700), MAXT = +(process.argv[3] ?? 350);
const dir = ROOT + "/replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz")).sort().reverse();
const R = {}; for (const b of JSON.parse(readFileSync(ROOT + "/data/standings-remote/standings.json")).leaderboard) R[b.name] = b.rating;
const OURS = new Set(["field-marshal", "foot-soldier", "quarter-master", "shock-trooper", "spy-master"]);
const rows = ["file,tick,fighter,bot,cls,map,x,y,ox,oy,hp,ohp,sees,dash_ready,push_ready,f_pad,f_behind,f_loaded,f_buffed,f_oppbuffed,f_ahead,situation,pad_spawning,gx,gy,x5,y5,x10,y10,x20,y20,x40,y40"];
let nO = 0, nT = 0, ng = 0;
for (const f of files) {
  if (Date.now() - T0 > 150000) { console.log("time cut at", f); break; }
  let txt, h; try { txt = gunzipSync(readFileSync(dir + "/" + f)).toString(); h = JSON.parse(txt.slice(0, txt.indexOf("\n"))); } catch (e) { continue; }
  const cls = b => OURS.has(b.name) ? "U" : (R[b.name] ?? 0) >= 2480 ? "T" : "x"; const B = { 1: h.bots.find(b => b.id === 1), 2: h.bots.find(b => b.id === 2) }; const c = { 1: cls(B[1]), 2: cls(B[2]) };
  if (c[1] === "x" || c[2] === "x" || (c[1] === "U" && c[2] === "U")) continue;
  const tt = c[1] === "T" && c[2] === "T"; if (tt) { if (nT++ >= MAXT) continue; } else if (nO++ >= MAXO) continue;
  let rep, sim; try { rep = parseReplay(txt); sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { continue; }
  const st = sim.states; ng++; const map = typeof h.map === "string" ? h.map : h.map?.name;
  for (let i = 0; i + 10 < st.length; i += 3) {
    const s = st[i];
    for (const id of [1, 2]) {
      const a = s.fighters.find(x => x.id === id), o = s.fighters.find(x => x.id === 3 - id); if (!a.alive || !o.alive) continue;
      const soon = p => p.available || (p.respawn_tick - s.tick <= 15 && p.respawn_tick >= s.tick);
      const near = kind => { let best = null, bd = 99; for (const p of s.pickups) if (p.kind === kind && soon(p)) { const d = H.chebyshev(a.pos, p.pos); if (d < bd) { bd = d; best = p.pos; } } return best; };
      const pw = near("power"), hl = near("health"); const d = H.chebyshev(a.pos, o.pos); const sees = H.canSee(s, a, o.pos) ? 1 : 0;
      const ab = (a.buffs?.power ?? 0) > s.tick, ob = (o.buffs?.power ?? 0) > s.tick;
      const fl = { pad: pw ? 1 : 0, behind: a.hp <= o.hp - 25 && hl ? 1 : 0, loaded: a.cooldowns.dash === 0 && a.cooldowns.repulsor === 0 && d <= 4 && sees ? 1 : 0, buffed: ab && !ob ? 1 : 0, oppbuffed: ob && !ab ? 1 : 0, ahead: a.hp >= o.hp + 25 ? 1 : 0 };
      let sit = "none", g = null;
      if (fl.behind) { sit = "behind"; g = hl; } else if (fl.pad) { sit = "pad_soon"; g = pw; } else if (fl.loaded) { sit = "loaded"; g = o.pos; } else if (fl.buffed) { sit = "buffed"; g = o.pos; } else if (fl.oppbuffed) { sit = "opp_buffed"; } else if (fl.ahead) { sit = "ahead"; g = o.pos; }
      const at = k => i + k < st.length ? st[i + k].fighters.find(x => x.id === id) : null; const q20 = at(20), q40 = at(40); const spawning = s.pickups.some(p => p.kind === "power" && !p.available && p.respawn_tick - s.tick <= 15 && p.respawn_tick >= s.tick) ? 1 : 0;
      const p5 = st[i + 5].fighters.find(x => x.id === id).pos, p10 = st[i + 10].fighters.find(x => x.id === id).pos;
      rows.push([f, s.tick, id, B[id].name, c[id], map, a.pos[0], a.pos[1], o.pos[0], o.pos[1], a.hp, o.hp, sees, a.cooldowns.dash === 0 ? 1 : 0, a.cooldowns.repulsor === 0 ? 1 : 0, fl.pad, fl.behind, fl.loaded, fl.buffed, fl.oppbuffed, fl.ahead, sit, spawning, g ? g[0] : "", g ? g[1] : "", p5[0], p5[1], p10[0], p10[1], q20 && q20.alive ? q20.pos[0] : "", q20 && q20.alive ? q20.pos[1] : "", q40 && q40.alive ? q40.pos[0] : "", q40 && q40.alive ? q40.pos[1] : ""].join(","));
    }
  }
}
writeFileSync("labels.csv", rows.join("\n") + "\n"); console.log("games", ng, "rows", rows.length - 1);
