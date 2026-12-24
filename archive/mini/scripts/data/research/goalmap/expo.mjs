import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
const ROOT = process.env.HOME + "/mnt/victris";
const { parseReplay, replayRuntime } = await import(ROOT + "/analysis/sim-x.mjs");
const H = replayRuntime.helpers; const T0 = Date.now();
const dir = ROOT + "/replays/corpus"; const files = readdirSync(dir).filter(f => f.endsWith(".gz")).sort().reverse();
const R = {}; for (const b of JSON.parse(readFileSync(ROOT + "/data/standings-remote/standings.json")).leaderboard) R[b.name] = b.rating;
const OURS = new Set(["field-marshal", "foot-soldier", "quarter-master", "shock-trooper", "spy-master"]);
const D8 = Object.values(H.DIR_VEC);
const wall = (m, p) => H.tileAt(m, p) === "#";
const blocked = (m, p, d) => { const n = [p[0] + d[0], p[1] + d[1]]; if (wall(m, n)) return true; if (d[0] && d[1]) return wall(m, [p[0] + d[0], p[1]]) || wall(m, [p[0], p[1] + d[1]]); return false; };
const slamDir = (m, v, d) => { let p = v; for (let k = 0; k < 3; k++) { if (blocked(m, p, d)) return true; p = [p[0] + d[0], p[1] + d[1]]; } return false; };
function reach(m, a, canMove, canDash, v) { // sets of end tiles: walk-only, with dash
  const W = [a], Dd = [];
  const step = (p, d) => blocked(m, p, d) ? null : [p[0] + d[0], p[1] + d[1]];
  if (canMove) for (const d of D8) { const n = step(a, d); if (n && !H.eq(n, v)) W.push(n); }
  if (canDash) for (const s of W.slice()) for (const d of D8) { let p = s; for (let k = 0; k < 3; k++) { const n = step(p, d); if (!n || H.eq(n, v)) break; p = n; Dd.push(p); } }
  if (canDash && canMove) { const base = []; for (const d of D8) { let p = a; for (let k = 0; k < 3; k++) { const n = step(p, d); if (!n || H.eq(n, v)) break; p = n; } base.push(p); } for (const s of base) for (const d of D8) { const n = step(s, d); if (n && !H.eq(n, v)) Dd.push(n); } }
  return [W, Dd];
}
const expo = (m, v, tiles) => tiles.some(q => H.chebyshev(q, v) === 1 && slamDir(m, v, [v[0] - q[0], v[1] - q[1]]));
const A = {}; const add = (k, f, x = 1) => { (A[k] ??= {})[f] = (A[k][f] ?? 0) + x; };
let nO = 0, nT = 0, ng = 0;
for (const f of files) {
  if (Date.now() - T0 > 155000) { console.log("time cut at", f); break; }
  let txt, h; try { txt = gunzipSync(readFileSync(dir + "/" + f)).toString(); h = JSON.parse(txt.slice(0, txt.indexOf("\n"))); } catch (e) { continue; }
  const cls = b => OURS.has(b.name) ? "U" : (R[b.name] ?? 0) >= 2480 ? "T" : "x"; const b1 = h.bots.find(b => b.id === 1), b2 = h.bots.find(b => b.id === 2); const c = { 1: cls(b1), 2: cls(b2) };
  if (c[1] === "x" || c[2] === "x" || (c[1] === "U" && c[2] === "U")) continue;
  const tt = c[1] === "T" && c[2] === "T"; if (tt) { if (nT++ >= 300) continue; } else if (nO++ >= 600) continue;
  let rep, sim; try { rep = parseReplay(txt); sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false }); } catch (e) { continue; }
  const st = sim.states; const m = st[0].map; ng++;
  for (let i = 0; i + 1 < st.length; i++) {
    const p = st[i], nx = st[i + 1];
    for (const vid of [1, 2]) {
      const V = p.fighters.find(x => x.id === vid), At = p.fighters.find(x => x.id === 3 - vid); if (!V.alive || !At.alive) continue;
      const key = c[vid] + c[3 - vid]; // victim class + attacker class
      const fam = c[vid] === "U" ? (vid === 1 ? b1 : b2).name : null;
      const d = H.chebyshev(V.pos, At.pos); add(key, "ticks"); if (d <= 5) add(key, "near5");
      const slammed = (nx.events ?? []).some(e => e.kind === "wall_slam" && e.target === vid);
      if (slammed) add(key, "slams");
      if (d > 5) { if (slammed) add(key, "slam_far"); continue; }
      const [W0, D0] = reach(m, At.pos, true, true, V.pos); const geoW = expo(m, V.pos, W0), geoD = geoW || expo(m, V.pos, D0);
      if (geoW) add(key, "geoWalk"); if (geoD) add(key, "geoAny");
      const stun = At.state === "stunned"; const rep0 = At.cooldowns.repulsor === 0 && !stun;
      let live = false, liveWalk = false;
      if (rep0) { const [W1, D1] = reach(m, At.pos, At.cooldowns.move === 0, At.cooldowns.dash === 0, V.pos); liveWalk = expo(m, V.pos, W1); live = liveWalk || expo(m, V.pos, D1); }
      if (rep0) add(key, "repReady"); if (rep0 && At.cooldowns.dash === 0) add(key, "repDashReady");
      if (live) { add(key, "live"); if (liveWalk) add(key, "liveWalk"); if (slammed) add(key, "slam_live"); const ld = V.hp - At.hp; add(key, ld <= -20 ? "live_behind" : ld >= 20 ? "live_ahead" : "live_level"); if (V.cooldowns.dash === 0) add(key, "live_vdash"); }
      else if (slammed) add(key, "slam_notlive");
      const ld = V.hp - At.hp; add(key, ld <= -20 ? "t_behind" : ld >= 20 ? "t_ahead" : "t_level");
      // what the victim does when live-exposed: is it still exposed next tick (if alive, not slammed)?
      // tiles from which victim would be safe: count of victim's one-step moves that remove exposure
      if (live && !slammed) { let safe = 0, opts = 0; for (const dv of D8) { if (blocked(m, V.pos, dv)) continue; const nv = [V.pos[0] + dv[0], V.pos[1] + dv[1]]; if (H.eq(nv, At.pos)) continue; opts++; const [W2, D2] = reach(m, At.pos, At.cooldowns.move === 0, At.cooldowns.dash === 0, nv); if (!(expo(m, nv, W2) || expo(m, nv, D2))) safe++; } add(key, "opts", opts); add(key, "safe", safe); if (safe > 0) add(key, "hadSafe"); }
    }
  }
}
writeFileSync("expo.json", JSON.stringify(A)); console.log("games", ng); 
for (const [k, a] of Object.entries(A)) { const P = (x, y) => (100 * (a[x] ?? 0) / (a[y] || 1)).toFixed(1) + "%"; console.log(`victim ${k[0]} attacker ${k[1]}: ticks ${a.ticks}, within 5 tiles ${P("near5", "ticks")} | slammable by position alone (attacker assumed ready): walk ${P("geoWalk", "near5")}, incl. dash ${P("geoAny", "near5")} of near ticks | attacker repulsor ready ${P("repReady", "near5")}, repulsor+dash ready ${P("repDashReady", "near5")} | LIVE slam threat ${P("live", "near5")} of near ticks = ${P("live", "ticks")} of all ticks (walk-only ${P("liveWalk", "near5")}) | slams ${a.slams}, of which from a live-threat tick ${P("slam_live", "slams")} | slam taken per live-threat tick ${P("slam_live", "live")} | live threat when victim behind 20+: ${P("live_behind", "t_behind")}, level: ${P("live_level", "t_level")}, ahead: ${P("live_ahead", "t_ahead")} | victim had a one-step move that removes the threat: ${P("hadSafe", "live")} of threat ticks (${P("safe", "opts")} of its moves) | victim's own dash ready during threat ${P("live_vdash", "live")}`); }
