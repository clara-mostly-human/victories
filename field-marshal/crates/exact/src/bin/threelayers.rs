//! threelayers PACK HABITS STILL SURE DIR LIST [--of NAME] [--show N] [--at GAME:TICK:SEAT].. [--ticks N] [--every K] [--first K] [--ms M]
//! [--threads N] [--record FILE] [--then N]: turns of recorded games by the three layers.
//!
//! LIST has a game a line: id, date, the two bots' names with | between them. Without --at it takes the first turns of each
//! mode it comes upon, every K-th tick from --first on, of the seat that is not --of (default songbird). --then: what really
//! happened in the N ticks after an --at.

use std::collections::HashMap;
use std::io::Write;
use victris_engine::crossing::Found;
use victris_engine::modes::Mode;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::state::State;
use victris_engine::tactics::attack_of;
use victris_engine::{Engine, RawTurn};
use victris_exact::go_of;
use victris_exact::layers::{Layers, Played};

fn show(l: &Layers, s: &State, x: usize, p: &Played, ticks: usize, really: &RawTurn) {
    let (e, c, t) = (l.e, &l.c, &p.found);
    for (i, who) in [(x, "we"), (1 - x, "they")] {
        let p = &s.fighters[i];
        let names: Vec<String> = e.rules.attacks.iter().zip(&p.cd_attack).map(|(a, cd)| format!("{} {}", a.name, if *cd > 0 { format!("in {cd}") } else { "ready".into() })).collect();
        println!("  {who}: {} hp at {:?}, step {}, dash {}, {}{}", p.hp, p.pos, if p.cd_move > 0 { format!("in {}", p.cd_move) } else { "ready".into() }, if p.cd_dash > 0 { format!("in {}", p.cd_dash) } else { "ready".into() }, names.join(", "), if p.power_until >= s.tick { format!(", power-up for {} more", p.power_until - s.tick + 1) } else { String::new() });
    }
    let pads: Vec<String> = e.map.pads.iter().enumerate().map(|(k, p)| format!("{:?} {:?} {}", p.kind, p.pos, match Facts::pad_clock(s, k) { 0 => "there".into(), t => format!("in {t}") })).collect();
    println!("  pads: {}", pads.join(", "));
    let whose = |i: u8| if i as usize == x { "ours" } else { "theirs" };
    s.projectiles().iter().for_each(|p| println!("  in the air: {} {} at {:?} on its way to {:?}", whose(p.owner), e.rules.attacks[p.attack as usize].name, p.pos, p.target));
    s.areas().iter().for_each(|a| println!("  about to land: {a:?}"));
    let turns: Vec<String> = e.map.pads.iter().enumerate().map(|(k, d)| {
        let of = |i: usize| c.facts.at(s, i).map(|at| c.facts.turns_to(at, d.pos));
        format!("{:?}: we {:?}, they {:?}, {:?}", d.pos, of(x), of(1 - x), c.facts.pad(s, x, k))
    }).collect();
    println!("  ticks to the pads: {}", turns.join("; "));
    let attack = |t: &RawTurn| attack_of(t).map_or("no shot", |a| e.rules.attacks[a].name.as_str()).to_string();
    println!("  mode {:?}, {:.0} ms ahead and {:.0} ms exact{}", t.mode, p.ms[0], p.ms[1], t.looks.as_ref().map_or(String::new(), |l| format!(" ({} and {} ticks with the real waits)", l[0].deep(), l[2].deep())));
    println!("  we play {} with {}; really played: {} with {}", go_name(go_of(&p.turn)), attack(&p.turn), go_name(go_of(really)), attack(really));
    let tell = |f: &Found| {
        let most: Vec<String> = f.ends.iter().take(3).map(|(k, t, p, at)| match k {
            Some(k) => format!("{:.0}% {:.0} hp after {t} ticks, {:?} v {:?}", 100.0 * p, c.pack.at(*k as usize).net, c.m.tile(at[0]), c.m.tile(at[1])),
            None => format!("{:.0}% the pad at {:?} after {t} ticks", 100.0 * p, c.m.tile(at[0])),
        }).collect();
        format!("{:.0}% within {ticks}, after {:.0} ticks, {:.0} hp ({})", 100.0 * f.odds, f.ticks, f.hp, most.join("; "))
    };
    for w in t.list.iter().take(6).chain(t.list.iter().skip(6).filter(|w| w.go == go_of(really))) {
        println!("  {:<9} {:+6.1} = tactics {:+.1} (ours by their habits {:+.1}, against their best {:+.1}; theirs at their best {:+.1}, zone {:+.1}, exact gives up {}), nudge {:+.1}{}{}", go_name(w.go), w.total(), w.tactics, w.ours, w.sure, -w.theirs, -w.zone,
            w.gives.map_or("?".into(), |g| format!("{:.1}{} with {}", g.0, if g.2 { "" } else { " or more" }, attack(&g.1))), w.nudge, w.start.map_or(String::new(), |s| format!(", STARTS a setup of {:.0} hp", s.0)), if w.go == go_of(really) { "   <- really played" } else { "" });
        if let Some(looks) = &t.looks {
            println!("            we get to: {}", tell(&c.follow(&looks[0], w.go, ticks)));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let (ticks, every, first, most, secs, threads) = (number("--ticks", 24), number("--every", 37), number("--first", 36), number("--show", 1), number("--ms", 400) as f64 / 1e3, number("--threads", 2));
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let mut record = all("--record").first().map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    let l = Layers::new(&Engine::shipped("columns-21"), &std::fs::read(&args[0]).unwrap(), &std::fs::read_to_string(&args[1]).unwrap(), &std::fs::read(&args[2]).unwrap(), &std::fs::read(&args[3]).unwrap()).unwrap();
    let game = |id: &str| std::fs::read_to_string(format!("{}/{id}.jsonl", args[4])).ok().and_then(|t| parse_replay(&t).ok());
    let mut shown: HashMap<&str, usize> = HashMap::new();
    let mut times: Vec<[f64; 2]> = Vec::new();
    for ask in all("--at") {
        let f: Vec<&str> = ask.split(':').collect();
        let (r, tick, x) = (game(f[0]).unwrap(), f[1].parse::<usize>().unwrap(), f[2].parse().unwrap());
        let mut s = r.engine.new_match(r.seed);
        r.ticks[..tick].iter().for_each(|t| {
            l.e.step(&mut s, &t.turns);
        });
        println!("\n{} tick {tick}", f[0]);
        show(&l, &s, x, &l.turn(&s, x, secs, threads).unwrap(), ticks, &r.ticks[tick].turns[x]);
        for t in r.ticks[tick..].iter().take(number("--then", 0)) {
            let did = |i: usize| format!("{} {}", go_name(go_of(&t.turns[i])), attack_of(&t.turns[i]).map_or("", |a| l.e.rules.attacks[a].name.as_str()));
            println!("  then tick {}: we {} hp {:?} {}, they {} hp {:?} {}", s.tick, s.fighters[x].hp, s.fighters[x].pos, did(x), s.fighters[1 - x].hp, s.fighters[1 - x].pos, did(1 - x));
            l.e.step(&mut s, &t.turns);
        }
    }
    if !all("--at").is_empty() {
        return;
    }
    for line in std::fs::read_to_string(&args[5]).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let who: Vec<&str> = f[2].split('|').collect();
        let Some(x) = (0..2).find(|x| who[1 - x].starts_with(&of) && !who[*x].starts_with(&of)) else { continue };
        let Some(r) = game(f[0]).filter(|r| r.engine.rules.hash == l.e.rules.hash) else { continue };
        let mut s = r.engine.new_match(r.seed);
        for (k, t) in r.ticks.iter().enumerate() {
            if s.result.is_some() {
                break;
            }
            if k % every == first % every && can_see(&l.e.rules, &l.e.map, s.fighters[0].pos, s.fighters[1].pos) {
                if let Some(p) = l.turn(&s, x, secs, threads) {
                    times.push(p.ms);
                    if let Some(w) = &mut record {
                        let mut v = l.record(&s, x, &p, ticks);
                        v["game"] = f[0].into();
                        v["really"] = serde_json::json!({ "go": go_name(go_of(&t.turns[x])), "attack": attack_of(&t.turns[x]).map(|a| &l.e.rules.attacks[a].name) });
                        writeln!(w, "{v}").unwrap();
                    }
                    let name = match p.found.mode { Mode::Pad(_) => "PAD", Mode::Heal(_) => "HEAL", Mode::Press => "PRESS", Mode::None => "NONE" };
                    let n = shown.entry(name).or_default();
                    // (a turn with a choice)
                    if *n < most && p.found.list.len() > 1 {
                        *n += 1;
                        println!("\n{name}: {} v {} {} tick {k}", who[x], who[1 - x], f[0]);
                        show(&l, &s, x, &p, ticks, &t.turns[x]);
                    }
                }
            }
            l.e.step(&mut s, &t.turns);
        }
        if shown.len() == 4 && shown.values().all(|n| *n >= most) && times.len() > 60 && record.is_none() {
            break;
        }
    }
    for (k, what) in ["ahead", "exact"].iter().enumerate() {
        let mut t: Vec<f64> = times.iter().map(|t| t[k]).collect();
        t.sort_by(f64::total_cmp);
        if !t.is_empty() {
            let at = |q: f64| t[(q * (t.len() - 1) as f64) as usize];
            println!("\n{} turns, {what} ms: middle {:.0}, 90% {:.0}, most {:.0}", t.len(), at(0.5), at(0.9), at(1.0));
        }
    }
}
