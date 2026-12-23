//! fromhere DIR LIST NET OUT --forms FILE [--ticks 40] [--lines 800] [--ms 100] [--at-once 4]: the three layers against today's network search from positions of
//! recorded games (LIST: name TAB replay TAB tick TAB seat), both seeing everything, `lines` a tick for the network, MS milliseconds for the exact solver.
//! FILE has a line for each form, its name and what it changes ("NAME switch=value ...", `Layers::set`; what one changes stays for the next); a name
//! that begins with "net" is the network against itself. In OUT/NAME.play a line of json for each position: `ticks` with both sides before the tick (place, hp,
//! ticks to the next step, dash, gun, push and frost, ticks of power left), what each did, and the hp each lost. With `--said 1` also `said`: what every layer said
//! of every way in each tick (`Layers::record`).

use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::state::State;
use victris_engine::tactics::attack_of;
use victris_engine::{Engine, RawTurn};
use victris_exact::{go_of, layers::Layers};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.windows(2).find(|a| a[0] == n).map(|a| a[1].clone());
    let number = |n: &str, or: usize| word(n).map_or(or, |a| a.parse().unwrap());
    let (ticks, lines, secs) = (number("--ticks", 40), number("--lines", 800) as u32, number("--ms", 100) as f64 / 1e3);
    let mut l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", number("--deep", 3)).unwrap();
    let net = PvNet::load(std::path::Path::new(&args[2])).expect("cannot read the network");
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let places: Vec<(&str, State, usize)> = list.lines().map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let (tick, mut s, mut turns) = (f[2].parse::<i32>().unwrap(), r.engine.new_match(r.seed), r.ticks.iter().map(|t| t.turns));
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        (line, s, f[3].parse().unwrap())
    }).collect();
    for form in std::fs::read_to_string(word("--forms").expect("--forms FILE")).unwrap().lines().filter(|f| !f.trim().is_empty()) {
        let mut words = form.split_whitespace();
        let name = words.next().unwrap();
        words.for_each(|w| { let (k, v) = w.split_once('=').unwrap(); l.set(k, v) });
        let (l, next, rows) = (&l, AtomicUsize::new(0), Mutex::new(Vec::new()));
        let one = || while let Some((line, s, x)) = places.get(next.fetch_add(1, Relaxed)) {
            let mut said = Vec::new();
            let (row, net) = play(l, &net, s, *x, name.starts_with("net"), ticks, lines, secs, (number("--said", 0) > 0).then_some(&mut said));
            let f: Vec<&str> = line.split('\t').collect();
            rows.lock().unwrap().push((net, json!({ "group": f[0], "game": f[1], "tick": s.tick, "seat": x, "ticks": row, "said": said }).to_string()));
        };
        std::thread::scope(|sc| (0..number("--at-once", 4)).for_each(|_| { sc.spawn(one); }));
        let rows = rows.into_inner().unwrap();
        std::fs::write(format!("{}/{name}.play", args[3]), rows.iter().map(|r| format!("{}\n", r.1)).collect::<String>()).unwrap();
        println!("{form}: {} positions, hp dealt less taken {:.1}", rows.len(), rows.iter().map(|r| r.0 as f64).sum::<f64>() / rows.len() as f64);
    }
}

/// The ticks from `s` on, and the hp fighter `x` dealt less those it lost.
#[allow(clippy::too_many_arguments)]
fn play(l: &Layers, net: &PvNet, s: &State, x: usize, both: bool, ticks: usize, lines: u32, secs: f64, mut said: Option<&mut Vec<Value>>) -> (Vec<Value>, i32) {
    let (mut s, mut rows, mut sum) = (*s, Vec::new(), 0);
    for _ in 0..ticks {
        if s.result.is_some() {
            break;
        }
        let mut search = Search::new(l.e, net, PvConfig { lead_at: 256, ..Default::default() });
        search.iterate(&s, lines);
        let mut turns = [search.best(0), search.best(1)];
        if !both {
            // (one after the other, so that a run takes one core and the solver has its time)
            let (exact, took) = l.judge(&s, x, secs, 1);
            let (found, ahead) = l.ahead(&s, x, 1);
            let played = found.map(|f| l.join(&s, x, f, exact.as_ref(), [ahead, took]));
            turns[x] = played.as_ref().map_or(RawTurn::IDLE, |p| p.turn);
            if let Some(said) = said.as_mut() {
                said.push(played.map_or(Value::Null, |p| l.record(&s, x, &p)));
            }
        }
        let side = |i: usize| {
            let (w, power) = waits(&s, i, &weapons(l.e));
            json!([s.fighters[i].pos, s.fighters[i].hp, w, power, go_of(&turns[i]), attack_of(&turns[i])])
        };
        let (mut row, was) = (vec![side(x), side(1 - x)], s.fighters.map(|f| f.hp));
        l.e.step(&mut s, &turns);
        let lost = [0, 1].map(|i| (was[i] - s.fighters[i].hp).max(0));
        row.push(json!([lost[x], lost[1 - x]]));
        sum += lost[1 - x] - lost[x];
        rows.push(Value::from(row));
    }
    (rows, sum)
}
