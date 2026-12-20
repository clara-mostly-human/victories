//! swings: the state of our fighter's games tick by tick, for finding the moments that come before
//! a loss of hp, and cutting start positions there (coordinator Dec 20 03:49Z, the answer key).
//!
//!   swings --list FILES.txt --us foot-soldier,field-marshal [--vs songbirdx_com] --csv OUT.csv
//!   swings --list FILES.txt --us ... --pick PICK.txt --out PREFIX
//!
//! FILES.txt names ladder replays (.jsonl, or .jsonl.gz read through `gzip -dc`). Each replay in
//! which one fighter is ours (--us) and, with --vs, the other is that bot, is played on the engine.
//!
//! --csv: one line a tick, the state at the start of the tick from our fighter's side:
//!   file, map, tick, last tick, our hp, their hp, chebyshev distance, whether we see them,
//!   power ticks left (ours, theirs), gun cooldown (ours, theirs), dash cooldown (ours, theirs),
//!   step cooldown (ours, theirs), and for the pad that is up or comes up soonest within 20 ticks:
//!   its kind, ticks until it is up (0 = up), our and their chebyshev distance to it ("-" if none).
//!   The hp over the next ticks is read off the later lines of the same game.
//!
//! --pick: lines "FILE TICK SET"; each game is cut at the start of TICK (the turns before it kept, in
//! azgen's format, as traps writes them) into PREFIX-SET.az. The arena replays the turns with both
//! trackers watching and the bots play on from there.
use std::collections::HashMap;
use std::io::{Read, Write};
use victris_engine::azdata::{GameLog, TickLog};
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn read(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(path).output().ok()?;
        String::from_utf8(out.stdout).ok()
    } else {
        let mut s = String::new();
        std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = arg(&args, "--list").expect("--list FILES.txt");
    let us: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let vs = arg(&args, "--vs");
    let csv = arg(&args, "--csv");
    let pick = arg(&args, "--pick");
    let prefix = arg(&args, "--out");
    let files: Vec<String> = std::fs::read_to_string(&list).expect("--list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut picks: HashMap<String, Vec<(i32, String)>> = HashMap::new();
    if let Some(p) = &pick {
        for l in std::fs::read_to_string(p).expect("--pick").lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            if v.len() == 3 {
                picks.entry(v[0].to_string()).or_default().push((v[1].parse().unwrap(), v[2].to_string()));
            }
        }
    }
    let mut out_csv = csv.as_ref().map(|c| std::io::BufWriter::new(std::fs::File::create(c).expect("--csv")));
    if let Some(w) = out_csv.as_mut() {
        writeln!(w, "file,map,tick,last,hp,ohp,dist,sees,pow,opow,gun,ogun,dash,odash,step,ostep,pad,pad_in,pad_d,pad_od").unwrap();
    }
    let mut sets: HashMap<String, Vec<u8>> = HashMap::new();
    let (mut read_n, mut used) = (0usize, 0usize);
    for f in &files {
        if pick.is_some() && !picks.contains_key(f) {
            continue;
        }
        let Some(text) = read(f) else { continue };
        read_n += 1;
        let Ok(r) = parse_replay(&text) else { continue };
        let name = |x: usize| r.bots.get(x).cloned().unwrap_or_default();
        let Some(x) = (0..2).find(|&x| us.contains(&name(x))) else { continue };
        if vs.as_ref().is_some_and(|v| *v != name(1 - x)) {
            continue;
        }
        used += 1;
        let e = &r.engine;
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(0);
        let mut s = e.new_match(r.seed);
        let mut turns: Vec<[victris_engine::RawTurn; 2]> = Vec::new();
        let last = r.ticks.len() as i32;
        let want: Vec<(i32, String)> = picks.get(f).cloned().unwrap_or_default();
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let tick = s.tick;
            for (pt, set) in want.iter().filter(|(pt, _)| *pt == tick) {
                let _ = pt;
                let ticks: Vec<TickLog> = turns.iter().map(|t| TickLog { turns: *t, q: None, pol: None, guess: [None; 2] }).collect();
                GameLog { seed: r.seed, z: 0, ticks }.write(sets.entry(set.clone()).or_default());
            }
            if let Some(w) = out_csv.as_mut() {
                let (a, b) = (&s.fighters[x], &s.fighters[1 - x]);
                let d = chebyshev(a.pos, b.pos);
                let sees = can_see(&e.rules, &e.map, a.pos, b.pos);
                let pw = |f: &victris_engine::state::Fighter| (f.power_until - tick).max(0);
                // the pad that is up, or comes up soonest within 20 ticks
                let mut best: Option<(i32, usize)> = None;
                for (i, p) in s.pads.iter().enumerate().take(e.map.pads.len()) {
                    let inn = if p.available { 0 } else { p.respawn_tick - tick };
                    if (0..=20).contains(&inn) && best.is_none_or(|(bi, _)| inn < bi) {
                        best = Some((inn, i));
                    }
                }
                let pad = match best {
                    Some((inn, i)) => {
                        let pd = &e.map.pads[i];
                        format!("{:?},{},{},{}", pd.kind, inn, chebyshev(a.pos, pd.pos), chebyshev(b.pos, pd.pos))
                    }
                    None => "-,-,-,-".into(),
                };
                writeln!(
                    w,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    f, e.map.name, tick, last, a.hp, b.hp, d, sees as u8, pw(a), pw(b),
                    a.cd_attack[gun], b.cd_attack[gun], a.cd_dash, b.cd_dash, a.cd_move, b.cd_move, pad
                )
                .unwrap();
            }
            turns.push(t.turns);
            e.step(&mut s, &t.turns);
        }
    }
    if let Some(p) = &prefix {
        for (set, bytes) in &sets {
            std::fs::write(format!("{p}-{set}.az"), bytes).expect("--out");
        }
    }
    eprintln!("swings: {read_n} replays read, {used} used; sets {:?}", sets.iter().map(|(k, v)| (k.clone(), v.len())).collect::<Vec<_>>());
}
