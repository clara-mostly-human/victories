//! The three layers as one player: the movement map crossed with the setups and the shots (`victris_engine::tactics`), the exact
//! solver for the next 3 ticks, and the strategy's nudge. For each turn it says what is played and what each layer said of every way to play it.

use crate::{Answer, Ask, Exact};
use serde_json::{json, Value};
use std::time::Instant;
use victris_engine::crossing::{onepass::{hot::Hot, padtables::PadTables, settled::{Running, Settled}, struck::Struck, OnePass, Paid}, Crossing};
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::{Area, State};
use victris_engine::tactics::{attack_of, played, settle, turn, Turn};
use victris_engine::{Engine, RawTurn};

/// The ticks the exact solver looks ahead; with a frost on us, or ours on them, as many as it takes to go off.
const EXACT: u32 = 3;
/// How far from the edge of our frost the other counts as near it, in tiles.
const OURS_NEAR: i32 = 1;

/// What can be changed about the live turn, for tests (`Layers::set`; in the environment VICTRIS_LAYERS_ and the word in capitals).
const SWITCHES: [&str; 9] = ["share", "caught", "here", "guard", "plan", "answer", "struck", "deep", "uses"];

pub struct Layers {
    pub e: &'static Engine,
    pub o: OnePass<'static>,
    exact: Exact,
    /// the weights of the other's move this very turn (`habits::Part::All`)
    now: Vec<f32>,
}

/// A turn worked out.
pub struct Played {
    pub turn: RawTurn,
    pub found: Turn,
    /// milliseconds: the ticks ahead, and the exact solver (they run side by side)
    pub ms: [f64; 2],
}

impl Layers {
    /// `pack`: the setups of the map (`setuppack`), `habits`: the weights of `bin/habits`, with what we and they get at an average place
    /// ("mean"), what a setup played brings and costs ("paid") and where the tables are those for all states of the power-ups what they were made with ("running"), `hot`: what
    /// gun, push and frost bring (`bin/hot`), `tables`: what every position is worth once every weapon is ready (`settled`; by `bin/onepass`, or the GPU program), `pads`: what the power pads add to that (`padtables`), `deep`: the ticks gone through with the real waits at most.
    pub fn new(e: &Engine, pack: &[u8], habits: &str, hot: &[u8], tables: &[u8], pads: Option<&[u8]>, deep: usize) -> Result<Layers, String> {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let habits: Value = serde_json::from_str(habits).map_err(|e| e.to_string())?;
        let weights = |k: &str| -> Result<Vec<f32>, String> { serde_json::from_value(habits["weights"][k].clone()).map_err(|e| format!("{k}: {e}")) };
        let pack: &'static Pack = Box::leak(Box::new(Pack::from_bytes(e, pack)?));
        let facts: &'static Facts = Box::leak(Box::new(Facts::of(e)));
        let mut c = Crossing::new(e, facts, pack, weights("weapons, now")?);
        c.real = 12.max(deep);
        let c: &'static Crossing<'static> = Box::leak(Box::new(c));
        let mut o = OnePass::new(e, c, Hot::read(e, c.m, hot)?);
        o.paid = habits.get("paid").map(Paid::read).transpose()?.unwrap_or_default();
        let mean = serde_json::from_value(habits["mean"].clone()).map_err(|e| format!("mean: {e}"))?;
        let running = habits.get("running").map(Running::read).transpose()?;
        o.settled = Settled::read(tables, c.m.homes.len() * c.m.tiles.len() * c.m.n_waits() * c.m.n_waits(), mean, running)?;
        o.pads = pads.map(|b| PadTables::read(e, c.m, b)).transpose()?;
        o.deep = deep;
        o.struck = Some(Struck::of(e, &o));
        let mut l = Layers { e, o, exact: Exact::new(e), now: weights("all, now")? };
        for (k, x) in habits["live"].as_object().into_iter().flatten() {
            l.set(k, x.as_str().ok_or("live: numbers with commas between them")?);
        }
        for k in SWITCHES {
            if let Ok(x) = std::env::var(format!("VICTRIS_LAYERS_{}", k.to_uppercase())) {
                l.set(k, &x);
            }
        }
        Ok(l)
    }

    /// One of `SWITCHES`; numbers with commas between them.
    pub fn set(&mut self, k: &str, x: &str) {
        let v: Vec<f32> = x.split(',').map(|x| x.parse().unwrap()).collect();
        let o = &mut self.o;
        match k {
            "caught" => o.caught = [v[0], v[1]],
            "here" => o.paid.here = v[0],
            "share" => o.paid.share = [v[0], v[1]],
            "guard" => o.guard = v[0],
            "plan" => o.plan = v[0] as usize,
            "answer" => o.answer = [v[0], v[1]],
            "struck" => o.strikes_ahead = v[0] != 0.0,
            "deep" => o.deep = v[0] as usize,
            "uses" => o.uses = [v[0], v[1], v[2], v[3]],
            _ => panic!("no switch {k}"),
        }
    }

    /// Fighter `x` of `s`, with the other where `s` has it. The exact solver gets `secs` seconds and `threads` cores.
    pub fn turn(&self, s: &State, x: usize, secs: f64, threads: usize) -> Option<Played> {
        let ((found, ahead), (exact, took)) = std::thread::scope(|sc| {
            let exact = sc.spawn(|| self.judge(s, x, secs, threads));
            let found = self.ahead(s, x, threads);
            (found, exact.join().unwrap())
        });
        Some(self.join(s, x, found?, exact.as_ref(), [ahead, took]))
    }

    /// What the exact solver says, and the milliseconds it took.
    pub fn judge(&self, s: &State, x: usize, secs: f64, threads: usize) -> (Option<Answer>, f64) {
        let t0 = Instant::now();
        let ask = |ticks: u32| self.exact.ask(s, x, &Ask { ticks, secs: secs - t0.elapsed().as_secs_f64(), threads, attacks: true, ..Default::default() });
        let mut found = ask(EXACT);
        if let Some(ticks) = self.frost(s, x).filter(|t| *t > EXACT) {
            // (only when it got through in time)
            let whole = |a: &Answer| a.attacks.iter().flatten().flatten().all(|r| r.exact);
            found = ask(ticks).filter(whole).or(found);
        }
        (found, t0.elapsed().as_secs_f64() * 1e3)
    }

    /// What the look many ticks ahead says, and the milliseconds it took.
    pub fn ahead(&self, s: &State, x: usize, threads: usize) -> (Option<Turn>, f64) {
        let t0 = Instant::now();
        (turn(&self.o, self.e, s, x, &self.now, threads), t0.elapsed().as_secs_f64() * 1e3)
    }

    /// Both together.
    pub fn join(&self, s: &State, x: usize, mut found: Turn, exact: Option<&Answer>, ms: [f64; 2]) -> Played {
        if let Some(a) = exact {
            found.list.iter_mut().for_each(|w| w.gives = a.attacks[w.go][w.attack.map_or(0, |a| a + 1)].map(|r| (r.gives, r.turn, r.exact)));
            settle(&mut found.list);
        }
        let turn = played(&self.o, self.e, s, x, &found.list[0], &found.replies);
        Played { turn, found, ms }
    }

    /// The ticks until the last frost of the other's goes off that would hit fighter `x` where it stands, or one of ours near the other.
    fn frost(&self, s: &State, x: usize) -> Option<u32> {
        let at = |i: usize| s.fighters[i].pos;
        let on = |a: &&Area| if a.owner as usize == x { chebyshev(a.pos, at(1 - x)) <= a.radius + OURS_NEAR } else { chebyshev(a.pos, at(x)) <= a.radius && self.e.map.in_blast(a.pos, a.radius, at(x)) };
        s.areas().iter().filter(on).map(|a| (a.explodes_tick - s.tick + 1).max(1) as u32).max()
    }

    /// What every layer said, as a line for the record.
    pub fn record(&self, s: &State, x: usize, p: &Played) -> Value {
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let name = |a: Option<usize>| a.map(|a| &self.e.rules.attacks[a].name);
        let side = |i: usize| {
            let f = &s.fighters[i];
            json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "power": if f.power_until >= s.tick { f.power_until - s.tick + 1 } else { 0 } })
        };
        let usual = self.o.usual(self.e, s, x);
        let ways: Vec<Value> = p.found.list.iter().map(|w| {
            json!({ "go": go_name(w.go), "attack": name(w.attack), "total": round(w.total()), "tactics": round(w.tactics), "nudge": round(w.nudge), "ours": round(w.ours), "theirs": round(w.theirs),
                "gives": w.gives.map(|g| round(g.0)), "gives exactly": w.gives.map(|g| g.2), "start": w.start.is_some(),
                "usual": (usual[w.go] * 1e4).round() / 1e4, "habit": p.found.habit.iter().find(|q| q.0 == w.go).map(|q| (q.1 * 1e4).round() / 1e4) })
        }).collect();
        json!({ "tick": s.tick, "seat": x, "us": side(x), "them": side(1 - x), "mode": format!("{:?}", p.found.mode), "ways": ways,
            "played": { "go": go_name(crate::go_of(&p.turn)), "attack": name(attack_of(&p.turn)) }, "ms": p.ms.map(|m| m.round()) })
    }
}
