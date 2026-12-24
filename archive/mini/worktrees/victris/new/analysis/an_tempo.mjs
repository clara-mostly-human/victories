import { readFileSync, readdirSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { parseReplay, replayRuntime } from "./sim-x.mjs";
const H = replayRuntime.helpers;
const files = readdirSync("../replays/corpus").filter(f => f.endsWith(".gz"));
const B = {}; const kinds = {}; const ends = {};
const bot = (n) => B[n] ??= { shots: 0, locked: 0, lockedHit: 0, free: 0, freeHit: 0, byD: {}, hitTaken: 0, hitTakenLocked: 0, dmgEvents: 0, moveHeld: 0, moveHeldClose: 0, closeTicks: 0, closeAble: 0, slamBy: 0, repUses: 0, repSlam: 0 };
for (const f of files) {
  const rep = parseReplay(gunzipSync(readFileSync(`../replays/corpus/${f}`)).toString());
  const sim = replayRuntime.simulate(rep, { keepStates: true, verifyHashes: false });
  const names = {}; for (const b of rep.header.bots) names[b.id] = b.name;
  const st = sim.states;
  // pending shots: projectile id -> {shooter, locked}
  const pend = new Map();
  for (let i = 0; i < rep.ticks.length; i++) {
    const s = st[i], n = st[i + 1]; if (!s || !n) break;
    for (const id of [1, 2]) {
      const me = s.fighters.find(x => x.id === id), en = s.fighters.find(x => x.id !== id); if (!me.alive || !en.alive) continue;
      const b = bot(names[id]); const turn = rep.ticks[i].turns[id] ?? {};
      const d = H.chebyshev(me.pos, en.pos); const vis = H.canSee(s, me, en.pos);
      if (vis && d <= 4) { b.closeTicks++; if (me.cooldowns.move === 0 && me.state === "idle") { b.closeAble++; if (!turn.move && !turn.dash) b.moveHeldClose++; } }
      if (turn.attack?.name === "repulsor" && me.cooldowns.repulsor === 0) b.repUses++;
      if (turn.attack?.name === "ranged" && me.cooldowns.ranged === 0 && vis) {
        const locked = en.cooldowns.move > 0 || en.state !== "idle"; // target cannot step this tick
        const dashable = en.cooldowns.dash === 0 && en.state === "idle";
        const key = locked ? (dashable ? "locked,dash up" : "locked,no dash") : "can step";
        const dk = d <= 2 ? "d<=2" : d <= 4 ? "d3-4" : "d>=5";
        const rec = { shooter: names[id], key, dk, hit: false };
        b.shots++; ((b.byD[dk] ??= {})[key] ??= { n: 0, h: 0 }).n++; rec.cell = b.byD[dk][key];
        // find the projectile spawned this tick by this owner
        const ev = n.events.find(e => e.kind === "projectile_spawn" && e.owner === id);
        const hitNow = n.events.find(e => (e.kind === "hit" || e.kind === "damage") && (e.attacker === id || e.owner === id || e.source === id));
        if (ev) pend.set(ev.projectile, rec);
        rec.tick = i;
        // immediate hit (within 2 tiles): detect via hp drop attributed below
        rec.enHp = en.hp;
      }
    }
    for (const e of n.events) { kinds[e.kind] = (kinds[e.kind] ?? 0) + 1; if (!kinds["_" + e.kind]) kinds["_" + e.kind] = JSON.stringify(e); 
      if (e.kind === "projectile_end") { ends[e.reason] = (ends[e.reason] ?? 0) + 1; const r = pend.get(e.projectile); if (r && !r.hit && e.reason !== "wall") { r.hit = true; r.cell.h++; } pend.delete(e.projectile); }
    }
  }
}
console.log(ends);
const show = ["StuartSutcliffe", "Shelbot4", "Shelbot3", "itmanry-arena", "sir-robin", "house-mbot", "house-champion", "im-lost-explorer", "house-kiter", "house-ts-starter", "foot-soldier"];
for (const n of show) { const b = B[n]; if (!b) continue;
  const cells = []; let L = 0, Lh = 0, F = 0, Fh = 0;
  for (const [dk, o] of Object.entries(b.byD)) for (const [k, c] of Object.entries(o)) { cells.push(`${dk}/${k}: ${c.h}/${c.n}`); if (k === "can step") { F += c.n; Fh += c.h; } else { L += c.n; Lh += c.h; } }
  console.log(n.padEnd(20), "shots", b.shots, "| at locked target", (L / b.shots).toFixed(2), "hit", (Lh / Math.max(1, L)).toFixed(2), "| at free target hit", (Fh / Math.max(1, F)).toFixed(2), "| holds move when close&able", (b.moveHeldClose / Math.max(1, b.closeAble)).toFixed(2));
  console.log("    ", cells.sort().join("  "));
}
