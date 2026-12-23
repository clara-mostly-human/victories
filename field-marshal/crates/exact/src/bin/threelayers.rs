//! threelayers DIR LIST [--show] [--deep N] [--ms M] [--threads N] [--at-once N] [--then N] [--replies] [--record FILE]: turns of recorded games by the
//! three layers, with what the bot has in DIR (`layers` in its playbook).
//!
//! LIST has a turn a line, tabs between: a group, the replay, the tick, our seat, and whatever else is to be kept. Printed after it: the
//! mode, what is played, what we and they are said to get, and the same for the best way with the move that was really played; with --then
//! the hp each lost within N ticks in the game itself. --replies: for each move of ours with no weapon what comes after each of the other's.

use std::io::Write;
use std::sync::Mutex;
use victris_engine::movemap::facts::Facts;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::state::State;
use victris_engine::tactics::attack_of;
use victris_engine::{Engine, RawTurn};
use victris_exact::go_of;
use victris_exact::layers::{Layers, Played};

fn show(l: &Layers, s: &State, x: usize, p: &Played, really: &RawTurn) {
    let (e, t) = (l.e, &p.found);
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
    let attack = |a: Option<usize>| a.map_or("no weapon", |a| e.rules.attacks[a].name.as_str()).to_string();
    println!("  mode {:?}, {:.0} ms ahead and {:.0} ms exact", t.mode, p.ms[0], p.ms[1]);
    println!("  we play {} with {}; really played: {} with {}", go_name(go_of(&p.turn)), attack(attack_of(&p.turn)), go_name(go_of(really)), attack(attack_of(really)));
    let really = (go_of(really), attack_of(really));
    for (k, w) in t.list.iter().enumerate().filter(|(k, w)| *k < 8 || (w.go, w.attack) == really) {
        println!("  {:>3} {:<9} {:<9} {:+6.1} = tactics {:+.1} (we get {:.1}, they get {:.1}, exact gives up {}), nudge {:+.1}{}{}", k + 1, go_name(w.go), attack(w.attack), w.total(), w.tactics, w.ours, w.theirs,
            w.gives.map_or("?".into(), |g| format!("{:.1}{}", g.0, if g.2 { "" } else { " or more" })), w.nudge, if w.start.is_some() { ", STARTS a setup" } else { "" }, if (w.go, w.attack) == really { "   <- really played" } else { "" });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let (secs, threads, then, shows) = (number("--ms", 400) as f64 / 1e3, number("--threads", 1), number("--then", 60), args.iter().any(|a| a == "--show"));
    let record = all("--record").first().map(|p| Mutex::new(std::io::BufWriter::new(std::fs::File::create(p).unwrap())));
    let read = |end: &str| std::fs::read(format!("{}/columns{end}", args[0])).unwrap();
    let mut l = Layers::new(&Engine::shipped("columns-21"), &read("-5hp.pack"), &String::from_utf8(read(".habits.json")).unwrap(), &read(".hot"), &read(".onepass"), std::fs::read(format!("{}/columns.pads", args[0])).ok().as_deref(), number("--deep", 6)).unwrap();
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let lines: Vec<&str> = list.lines().collect();
    if let Some(forms) = all("--forms").first() {
        return in_forms(&mut l, &lines, &std::fs::read_to_string(forms).unwrap(), &all("--out")[0], secs, number("--at-once", 1));
    }
    let (next, times) = (std::sync::atomic::AtomicUsize::new(0), Mutex::new(Vec::new()));
    let one = || {
        while let Some(line) = lines.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let f: Vec<&str> = line.split('\t').collect();
            let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
            let mut s = r.engine.new_match(r.seed);
            let mut turns = r.ticks.iter().map(|t| t.turns);
            while s.tick < tick && s.result.is_none() {
                l.e.step(&mut s, &turns.next().unwrap());
            }
            let Some(p) = l.turn(&s, x, secs, threads) else { continue };
            let mut rest = turns.clone();
            let really = turns.next().map(|t| t[x]).unwrap_or(p.turn);
            let mut n = s;
            // (what they lost, what we lost)
            let mut lost = [0; 2];
            for _ in 0..then {
                let Some(t) = rest.next().filter(|_| n.result.is_none()) else { break };
                let was = n.fighters.map(|f| f.hp);
                l.e.step(&mut n, &t);
                (0..2).for_each(|k| lost[k] += (was[[1 - x, x][k]] - n.fighters[[1 - x, x][k]].hp).max(0));
            }
            let best = &p.found.list[0];
            let same = p.found.list.iter().find(|w| w.go == go_of(&really));
            let mut out = times.lock().unwrap();
            println!("{line}\t{:?}\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}", p.found.mode, go_name(best.go), best.attack.map_or("-", |a| &l.e.rules.attacks[a].name), best.ours, best.theirs, same.map_or(f32::NAN, |w| w.ours), same.map_or(f32::NAN, |w| w.theirs), lost[0], lost[1]);
            if shows {
                show(&l, &s, x, &p, &really);
            }
            if args.iter().any(|a| a == "--replies") {
                for (go, after) in l.o.leads(l.e, &s, x, None) {
                    let odds = |g: usize| if after.len() == 1 { 1.0 } else { p.found.replies.iter().find(|r| r.0 == g).map_or(0.0, |r| r.1) };
                    println!("  {}: {}", go_name(go), after.iter().map(|a| format!("{} {:.0}%x{:.2} {:.0}/{:.0}", go_name(a.go), 100.0 * odds(a.go), a.often, a.ours, a.theirs)).collect::<Vec<_>>().join(", "));
                }
            }
            out.push(p.ms);
            if let Some(w) = &record {
                let mut v = l.record(&s, x, &p);
                (v["game"], v["group"]) = (f[1].into(), f[0].into());
                v["really"] = serde_json::json!({ "go": go_name(go_of(&really)), "attack": victris_engine::tactics::attack_of(&really).map(|a| &l.e.rules.attacks[a].name) });
                writeln!(w.lock().unwrap(), "{v}").unwrap();
            }
        }
    };
    std::thread::scope(|sc| (0..number("--at-once", 1)).for_each(|_| { sc.spawn(one); }));
    let times = times.into_inner().unwrap();
    for (k, what) in ["ahead", "exact"].iter().enumerate() {
        let mut t: Vec<f64> = times.iter().map(|t| t[k]).collect();
        t.sort_by(f64::total_cmp);
        if !t.is_empty() {
            let at = |q: f64| t[(q * (t.len() - 1) as f64) as usize];
            eprintln!("{} turns, {what} ms: on average {:.0}, middle {:.0}, 90% {:.0}, most {:.0}", t.len(), t.iter().sum::<f64>() / t.len() as f64, at(0.5), at(0.9), at(1.0));
        }
    }
}

/// Every turn of the list in many forms: `forms` has a line for each, its name and what it changes ("NAME switch=value ...", `Layers::set`; what one
/// changes stays for the next). Of each form a file OUT/NAME.rec as `--record` makes it, and on the screen how long its look ahead took. The exact solver
/// is asked once a turn.
fn in_forms(l: &mut Layers, lines: &[&str], forms: &str, out: &str, secs: f64, threads: usize) {
    let each = |n: usize, one: &(dyn Fn(usize) + Sync)| {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|sc| (0..threads).for_each(|_| { sc.spawn(|| loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if i >= n { break } one(i) }); }));
    };
    let turns: Vec<Mutex<Option<_>>> = lines.iter().map(|_| Mutex::new(None)).collect();
    {
        let l = &*l;
        each(lines.len(), &|i| {
            let f: Vec<&str> = lines[i].split('\t').collect();
            let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
            let mut s = r.engine.new_match(r.seed);
            let mut turns_of = r.ticks.iter().map(|t| t.turns);
            while s.tick < tick && s.result.is_none() {
                l.e.step(&mut s, &turns_of.next().unwrap());
            }
            *turns[i].lock().unwrap() = Some((s, x, l.judge(&s, x, secs, 1)));
        });
    }
    for form in forms.lines().filter(|f| !f.trim().is_empty()) {
        let mut words = form.split_whitespace();
        let name = words.next().unwrap();
        words.for_each(|w| { let (k, v) = w.split_once('=').unwrap(); l.set(k, v) });
        let (l, rows) = (&*l, Mutex::new(Vec::new()));
        each(lines.len(), &|i| {
            let turn = turns[i].lock().unwrap();
            let (s, x, exact) = turn.as_ref().unwrap();
            let (Some(found), ms) = l.ahead(s, *x, 1) else { return };
            let p = l.join(s, *x, found, exact.0.as_ref(), [ms, exact.1]);
            let f: Vec<&str> = lines[i].split('\t').collect();
            let mut v = l.record(s, *x, &p);
            (v["game"], v["group"]) = (f[1].into(), f[0].into());
            rows.lock().unwrap().push((ms, v.to_string()));
        });
        let mut rows = rows.into_inner().unwrap();
        std::fs::write(format!("{out}/{name}.rec"), rows.iter().map(|r| format!("{}\n", r.1)).collect::<String>()).unwrap();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{form}: {} turns, ahead ms on average {:.0}, 90% {:.0}, most {:.0}", rows.len(), rows.iter().map(|r| r.0).sum::<f64>() / rows.len() as f64, rows[rows.len() * 9 / 10].0, rows.last().unwrap().0);
    }
}
