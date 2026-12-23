//! threelayers PACK HABITS STILL DIR LIST [--of NAME] [--show N] [--at GAME:TICK:SEAT].. [--ticks N] [--every K]: turns of recorded games by
//! the three layers.
//!
//! LIST has a game a line: id, date, the two bots' names with | between them. Without --at it takes the first turns of each
//! mode it comes upon, every K-th tick, of the seat that is not --of (default songbird).

use std::collections::HashMap;
use std::time::Instant;
use victris_engine::crossing::Crossing;
use victris_engine::modes::Mode;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::tactics::{turn, Turn};
use victris_engine::{Engine, RawTurn};

fn show(c: &Crossing, e: &Engine, s: &State, x: usize, t: &Turn, ticks: usize, really: &RawTurn, ms: f64) {
    for (i, who) in [(x, "we"), (1 - x, "they")] {
        let p = &s.fighters[i];
        let names: Vec<String> = e.rules.attacks.iter().zip(&p.cd_attack).map(|(a, cd)| format!("{} {}", a.name, if *cd > 0 { format!("in {cd}") } else { "ready".into() })).collect();
        println!("  {who}: {} hp at {:?}, step {}, dash {}, {}{}", p.hp, p.pos, if p.cd_move > 0 { "next tick" } else { "ready" }, if p.cd_dash > 0 { format!("in {}", p.cd_dash) } else { "ready".into() }, names.join(", "), if p.power_until >= s.tick { format!(", power-up for {} more", p.power_until - s.tick + 1) } else { String::new() });
    }
    let pads: Vec<String> = e.map.pads.iter().enumerate().map(|(k, p)| format!("{:?} {:?} {}", p.kind, p.pos, match Facts::pad_clock(s, k) { 0 => "there".into(), t => format!("in {t}") })).collect();
    println!("  pads: {}", pads.join(", "));
    println!("  mode {:?}, worked out in {ms:.0} ms ({} and {} ticks with the real waits); really played: {} {:?}", t.mode, t.looks[0].deep(), t.looks[1].deep(), go_name(go_of(really)), victris_engine::tactics::attack_of(really).map(|a| &e.rules.attacks[a].name));
    let tell = |f: &victris_engine::crossing::Found| {
        let most: Vec<String> = f.ends.iter().take(2).map(|(k, t, p, at)| match k {
            Some(k) => format!("{:.0}% {:.0} hp after {t} ticks, {:?} v {:?}", 100.0 * p, c.pack.at(*k as usize).net, c.m.tile(at[0]), c.m.tile(at[1])),
            None => format!("{:.0}% the pad at {:?} after {t} ticks", 100.0 * p, c.m.tile(at[0])),
        }).collect();
        format!("{:.0}% within {ticks}, after {:.0} ticks, {:.0} hp ({})", 100.0 * f.odds, f.ticks, f.hp, most.join("; "))
    };
    for w in t.list.iter().take(5).chain(t.list.iter().skip(5).filter(|w| w.go == go_of(really))) {
        println!("  {:<9} {:+6.1} = ours {:+.1}, theirs {:+.1}, air {:+.1}, zone {:+.1}, nudge {:+.1}{}{}", go_name(w.go), w.total(), w.ours, -w.theirs, -w.air, -w.zone, w.nudge, w.start.map_or(String::new(), |s| format!(", STARTS a setup of {:.0} hp", s.0)), if w.go == go_of(really) { "   <- really played" } else { "" });
        println!("            we get to: {}", tell(&c.follow(&t.looks[0], w.go, ticks)));
    }
    println!("  they, moving as they really did: {}", "");
    println!("            get to: {}", tell(&c.follow(&t.looks[1], 0, ticks)));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let (ticks, every, most) = (number("--ticks", 24), number("--every", 37), number("--show", 1));
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let facts = Facts::of(&e);
    let mut c = Crossing::new(&e, facts, &pack, w("map, after"));
    c.read_still(&std::fs::read(&args[2]).unwrap()).unwrap();
    let now = w("all, now");
    let game = |id: &str| std::fs::read_to_string(format!("{}/{id}.jsonl", args[3])).ok().and_then(|t| parse_replay(&t).ok());
    let mut shown: HashMap<&str, usize> = HashMap::new();
    let mut times = Vec::new();
    for ask in all("--at") {
        let f: Vec<&str> = ask.split(':').collect();
        let (r, tick, x) = (game(f[0]).unwrap(), f[1].parse::<usize>().unwrap(), f[2].parse().unwrap());
        let mut s = r.engine.new_match(r.seed);
        r.ticks[..tick].iter().for_each(|t| {
            e.step(&mut s, &t.turns);
        });
        let t0 = Instant::now();
        println!("\n{} tick {tick}", f[0]);
        match turn(&c, &e, &s, x, &now) {
            Some(t) => show(&c, &e, &s, x, &t, ticks, &r.ticks[tick].turns[x], t0.elapsed().as_secs_f64() * 1e3),
            None => println!("  one of the two is stunned or slowed"),
        }
    }
    if !all("--at").is_empty() {
        return;
    }
    for l in std::fs::read_to_string(&args[4]).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let who: Vec<&str> = f[2].split('|').collect();
        let Some(x) = (0..2).find(|x| who[1 - x].starts_with(&of) && !who[*x].starts_with(&of)) else { continue };
        let Some(r) = game(f[0]).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
        let mut s = r.engine.new_match(r.seed);
        for (k, t) in r.ticks.iter().enumerate() {
            if s.result.is_some() {
                break;
            }
            if k % every == every - 1 && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                let t0 = Instant::now();
                if let Some(found) = turn(&c, &e, &s, x, &now) {
                    let ms = t0.elapsed().as_secs_f64() * 1e3;
                    times.push(ms);
                    let name = match found.mode { Mode::Pad(_) => "PAD", Mode::Heal(_) => "HEAL", Mode::Press => "PRESS", Mode::None => "NONE" };
                    let n = shown.entry(name).or_default();
                    if *n < most {
                        *n += 1;
                        println!("\n{name}: {} v {} {} tick {k}", who[x], who[1 - x], f[0]);
                        show(&c, &e, &s, x, &found, ticks, &t.turns[x], ms);
                    }
                }
            }
            e.step(&mut s, &t.turns);
        }
        if shown.len() == 4 && shown.values().all(|n| *n >= most) && times.len() > 100 {
            break;
        }
    }
    times.sort_by(f64::total_cmp);
    if !times.is_empty() {
        let at = |q: f64| times[(q * (times.len() - 1) as f64) as usize];
        println!("\n{} turns, ms: middle {:.0}, 90% {:.0}, most {:.0}", times.len(), at(0.5), at(0.9), at(1.0));
    }
}
