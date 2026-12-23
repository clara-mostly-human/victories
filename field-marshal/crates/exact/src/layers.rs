//! The three layers as one player: the movement map crossed with the setups and the shots (`victris_engine::tactics`), the exact
//! solver for the next 3 ticks, and the strategy's nudge. For each turn it says what is played and what each layer said of every way to play it.

use crate::{Ask, Exact};
use serde_json::{json, Value};
use std::time::Instant;
use victris_engine::crossing::{onepass::{hot::Hot, settled::{Running, Settled}, OnePass}, Crossing};
use victris_engine::movemap::facts::Facts;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::tactics::{attack_of, played, settle, turn, Turn};
use victris_engine::{Engine, RawTurn};

/// The ticks the exact solver looks ahead.
const EXACT: u32 = 3;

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
    /// ("mean") and where the tables are those for all states of the power-ups what they were made with ("running"), `hot`: what
    /// gun, push and frost bring (`bin/hot`), `tables`: what every position is worth once every weapon is ready (`settled`; by `bin/onepass`, or the GPU program), `deep`: the ticks gone through with the real waits at most.
    pub fn new(e: &Engine, pack: &[u8], habits: &str, hot: &[u8], tables: &[u8], deep: usize) -> Result<Layers, String> {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let habits: Value = serde_json::from_str(habits).map_err(|e| e.to_string())?;
        let weights = |k: &str| -> Result<Vec<f32>, String> { serde_json::from_value(habits["weights"][k].clone()).map_err(|e| format!("{k}: {e}")) };
        let pack: &'static Pack = Box::leak(Box::new(Pack::from_bytes(e, pack)?));
        let facts: &'static Facts = Box::leak(Box::new(Facts::of(e)));
        let mut c = Crossing::new(e, facts, pack, weights("weapons, now")?);
        c.real = deep;
        let c: &'static Crossing<'static> = Box::leak(Box::new(c));
        let mut o = OnePass::new(e, c, Hot::read(e, c.m, hot)?);
        let mean = serde_json::from_value(habits["mean"].clone()).map_err(|e| format!("mean: {e}"))?;
        let running = habits.get("running").map(Running::read).transpose()?;
        o.settled = Settled::read(tables, c.m.homes.len() * c.m.tiles.len() * c.m.n_waits() * c.m.n_waits(), mean, running)?;
        Ok(Layers { e, o, exact: Exact::new(e), now: weights("all, now")? })
    }

    /// Fighter `x` of `s`, with the other where `s` has it. The exact solver gets `secs` seconds and `threads` cores.
    pub fn turn(&self, s: &State, x: usize, secs: f64, threads: usize) -> Option<Played> {
        let (found, exact) = std::thread::scope(|sc| {
            let exact = sc.spawn(|| {
                let t0 = Instant::now();
                (self.exact.ask(s, x, &Ask { ticks: EXACT, secs, threads, attacks: true, ..Default::default() }), t0.elapsed().as_secs_f64() * 1e3)
            });
            let t0 = Instant::now();
            let found = turn(&self.o, self.e, s, x, &self.now, threads);
            (found.map(|f| (f, t0.elapsed().as_secs_f64() * 1e3)), exact.join().unwrap())
        });
        let ((mut found, ahead), (exact, took)) = (found?, exact);
        if let Some(a) = exact {
            found.list.iter_mut().for_each(|w| w.gives = a.attacks[w.go][w.attack.map_or(0, |a| a + 1)].map(|r| (r.gives, r.turn, r.exact)));
            settle(&mut found.list);
        }
        let turn = played(&self.o, self.e, s, x, found.list.first()?, &found.replies);
        Some(Played { turn, found, ms: [ahead, took] })
    }

    /// What every layer said, as a line for the record.
    pub fn record(&self, s: &State, x: usize, p: &Played) -> Value {
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let name = |a: Option<usize>| a.map(|a| &self.e.rules.attacks[a].name);
        let side = |i: usize| {
            let f = &s.fighters[i];
            json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "power": if f.power_until >= s.tick { f.power_until - s.tick + 1 } else { 0 } })
        };
        let ways: Vec<Value> = p.found.list.iter().map(|w| {
            json!({ "go": go_name(w.go), "attack": name(w.attack), "total": round(w.total()), "tactics": round(w.tactics), "nudge": round(w.nudge), "ours": round(w.ours), "theirs": round(w.theirs),
                "gives": w.gives.map(|g| round(g.0)), "gives exactly": w.gives.map(|g| g.2), "start": w.start.is_some() })
        }).collect();
        json!({ "tick": s.tick, "seat": x, "us": side(x), "them": side(1 - x), "mode": format!("{:?}", p.found.mode), "ways": ways,
            "played": { "go": go_name(crate::go_of(&p.turn)), "attack": name(attack_of(&p.turn)) }, "ms": p.ms.map(|m| m.round()) })
    }
}
