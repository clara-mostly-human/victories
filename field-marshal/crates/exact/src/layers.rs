//! The three layers as one player: the movement map crossed with the setups (`victris_engine::tactics`), the exact solver for
//! the next 3 ticks, and the strategy's nudge. For each turn it says what is played and what each layer said of every move.

use crate::{Ask, Exact};
use serde_json::{json, Value};
use std::time::Instant;
use victris_engine::crossing::{Crossing, Found};
use victris_engine::movemap::facts::Facts;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::tactics::{attack_of, settle, turn, Turn};
use victris_engine::{Engine, RawTurn};

/// The ticks the exact solver looks ahead.
const EXACT: u32 = 3;

pub struct Layers {
    pub e: &'static Engine,
    pub c: Crossing<'static>,
    exact: Exact,
    /// the weights of the other's move this very turn (`habits::Part::All`)
    now: Vec<f32>,
}

/// A turn worked out.
pub struct Played {
    pub turn: RawTurn,
    pub found: Turn,
    /// milliseconds: the ticks ahead both ways, and the exact solver (they run side by side)
    pub ms: [f64; 2],
}

impl Layers {
    /// `pack`: the setups of the map (`setuppack`), `habits`: the weights of `bin/habits`, `still`: `bin/crossing --work-out`, `sure`:
    /// the same form from the GPU program, both sides at their best.
    pub fn new(e: &Engine, pack: &[u8], habits: &str, still: &[u8], sure: &[u8]) -> Result<Layers, String> {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let habits: Value = serde_json::from_str(habits).map_err(|e| e.to_string())?;
        let weights = |k: &str| -> Result<Vec<f32>, String> { serde_json::from_value(habits["weights"][k].clone()).map_err(|e| format!("{k}: {e}")) };
        let pack: &'static Pack = Box::leak(Box::new(Pack::from_bytes(e, pack)?));
        let facts: &'static Facts = Box::leak(Box::new(Facts::of(e)));
        let mut c = Crossing::new(e, facts, pack, weights("map, after")?);
        c.read_still(still)?;
        c.read_sure(sure)?;
        Ok(Layers { e, c, exact: Exact::new(e), now: weights("all, now")? })
    }

    /// Fighter `x` of `s`, with the other where `s` has it. The exact solver gets `secs` seconds and `threads` cores.
    pub fn turn(&self, s: &State, x: usize, secs: f64, threads: usize) -> Option<Played> {
        let (found, exact) = std::thread::scope(|sc| {
            let exact = sc.spawn(|| {
                let t0 = Instant::now();
                (self.exact.ask(s, x, &Ask { ticks: EXACT, secs, threads, ..Default::default() }), t0.elapsed().as_secs_f64() * 1e3)
            });
            let t0 = Instant::now();
            let found = turn(&self.c, self.e, s, x, &self.now);
            (found.map(|f| (f, t0.elapsed().as_secs_f64() * 1e3)), exact.join().unwrap())
        });
        let ((mut found, ahead), (exact, took)) = (found?, exact);
        if let Some(a) = exact {
            found.list.iter_mut().for_each(|w| w.gives = a.goes[w.go].map(|r| (r.gives, r.turn, r.exact)));
            settle(&mut found.list);
        }
        let best = found.list.first()?;
        // a setup that is on is started with its own turn; else the shot that goes with the move is the exact solver's
        let turn = match (&best.start, &best.gives) {
            (Some((hp, t)), _) if *hp >= best.ours => *t,
            (_, Some((_, t, _))) => *t,
            _ => victris_engine::movemap::turn_of(best.go),
        };
        Some(Played { turn, found, ms: [ahead, took] })
    }

    /// What every layer said, as a line for the record.
    pub fn record(&self, s: &State, x: usize, p: &Played, ticks: usize) -> Value {
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let side = |i: usize| {
            let f = &s.fighters[i];
            json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "power": if f.power_until >= s.tick { f.power_until - s.tick + 1 } else { 0 } })
        };
        let moves: Vec<Value> = p.found.list.iter().map(|w| {
            json!({ "go": go_name(w.go), "total": round(w.total()), "tactics": round(w.tactics), "nudge": round(w.nudge), "ours": round(w.ours), "sure": round(w.sure), "theirs": round(w.theirs), "zone": round(w.zone),
                "air": round(w.air), "gives": w.gives.map(|g| round(g.0)), "gives exactly": w.gives.map(|g| g.2), "start": w.start.map(|s| round(s.0)) })
        }).collect();
        let into = |f: Found| {
            let ends: Vec<Value> = f.ends.iter().map(|(k, t, odds, at)| json!({ "setup": k, "hp": k.map(|k| round(self.c.pack.at(k as usize).net)), "tick": t, "odds": round(*odds), "at": at.map(|a| self.c.m.tile(a)) })).collect();
            json!({ "odds": round(f.odds), "ticks": round(f.ticks), "hp": round(f.hp), "ends": ends })
        };
        let best = p.found.list.first().map_or(0, |w| w.go);
        let into = p.found.looks.as_ref().map(|l| into(self.c.follow(&l[0], best, ticks)));
        json!({ "tick": s.tick, "seat": x, "us": side(x), "them": side(1 - x), "mode": format!("{:?}", p.found.mode), "moves": moves, "we get to": into,
            "played": { "go": go_name(crate::go_of(&p.turn)), "attack": attack_of(&p.turn).map(|a| &self.e.rules.attacks[a].name) }, "ms": p.ms.map(|m| m.round()) })
    }
}
