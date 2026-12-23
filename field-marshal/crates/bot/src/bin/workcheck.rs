//! workcheck: whether what a bot kept of its solves (`marshal::worked`) is so.
//!
//!   workcheck FILE.whole... [--most N] [--secs S] [--other K] [--threads T] [--save DIR]
//!
//! FILE.whole: records with the whole position behind each (a game played with VICTRIS_WORKED_WHOLE=N). Each position is solved
//! again from nothing: a worth has to come out the same, a "no more than" has to hold. So are up to K other positions of the file with
//! the same key. Then the shots of up to K others are put in the place of the shots of its own, or beside them: where the record
//! still holds by its own rule (`fits`), that position is solved too.
//! --save DIR: these solves are kept as a bot's are: how much slower that makes them (run it without, too).

use marshal::storeplay::solver::{afresh, fits, guarantees};
use marshal::worked::{Record, Said, Saver};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::{Engine, State};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let save = args.iter().position(|a| a == "--save").map(|i| {
        args.remove(i);
        args.remove(i)
    });
    let mut num = |name: &str, or: f64| match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            args.remove(i).parse().expect("a number")
        }
        None => or,
    };
    let (most, secs, other, threads) = (num("--most", 2000.0) as usize, num("--secs", 5.0), num("--other", 6.0) as usize, num("--threads", 2.0) as usize);
    let mut all: Vec<(&'static Engine, State, Record)> = Vec::new();
    let mut maps: BTreeMap<String, &'static Engine> = BTreeMap::new();
    for f in &args {
        for l in std::fs::read_to_string(f).expect("a file").lines() {
            let v: serde_json::Value = serde_json::from_str(l).expect("a line");
            let e = *maps.entry(v["map"].as_str().expect("a map").to_string()).or_insert_with_key(|m| Box::leak(Box::new(Engine::shipped(m))));
            let h = v["record"].as_str().expect("a record");
            let b: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect();
            all.push((e, marshal::situation::from_json(e, &v["state"]).expect("a position"), Record::get(&b).expect("a record").0));
        }
    }
    let step = (all.len() / most.max(1)).max(1);
    let next = AtomicUsize::new(0);
    let mut alike: HashMap<u128, Vec<usize>> = HashMap::new();
    all.iter().enumerate().for_each(|(i, a)| alike.entry(a.2.key).or_default().push(i));
    // by ticks and what is said: right, wrong, not solved in time, seconds; the same for other shots, and how many the rule passed over
    let sums: Mutex<BTreeMap<(u8, u8), [f64; 9]>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let i = next.fetch_add(step, Relaxed);
                let Some((e, s, w)) = all.get(i) else { break };
                let (mut sum, mut passed) = ([0.0; 9], 0.0);
                let mut look = |s: &State, first: usize, at: usize| {
                    let from = Instant::now();
                    let v = match w.said {
                        Said::FloorFirst | Said::FloorSecond => {
                            let who = first ^ (w.said == Said::FloorSecond) as usize;
                            guarantees(e, s, who, w.ticks as u32, w.v as i32, secs).map(|more| more as i32 as f64)
                        }
                        _ => afresh(e, s, first, w.ticks as u32, secs, &Saver::of(e, save.as_deref().unwrap_or(""), 0, first)),
                    };
                    sum[at + 3] += from.elapsed().as_secs_f64();
                    let Some(v) = v else {
                        sum[at + 2] += 1.0;
                        return;
                    };
                    let ok = match w.said {
                        Said::Worth | Said::Gives => (v - w.v as f64).abs() < 2e-3,
                        Said::First => v <= w.v as f64 + 2e-3,
                        Said::Second => -v <= w.v as f64 + 2e-3,
                        // (1: it can guarantee more)
                        Said::FloorFirst | Said::FloorSecond => v == 0.0,
                    };
                    sum[at + !ok as usize] += 1.0;
                    if !ok {
                        println!("WRONG {} {:?} {} by the record, {v} to the first by itself: {}", if at == 0 { "itself" } else { "with other shots" }, w.said, w.v, serde_json::json!({ "map": e.map.name, "ticks": w.ticks, "first": first, "state": marshal::situation::to_json(e, s) }));
                    }
                };
                match fits(e, s, w) {
                    Some(first) => look(s, first, 0),
                    None => println!("DOES NOT FIT its own position: {} ticks {:?}", w.ticks, w.said),
                }
                // the same key, met at another place or with other things that can't matter
                let l = &alike[&w.key];
                for k in 1..=other.min(l.len()) {
                    let q = &all[l[(i + k * 7919) % l.len()]].1;
                    if q != s {
                        fits(e, q, w).map(|first| look(q, first, 0)).unwrap_or_else(|| println!("DOES NOT FIT a position of its key"));
                    }
                }
                for k in 1..=other {
                    let (o, q, _) = &all[(i + k * 7919) % all.len()];
                    if !std::ptr::eq(*o, *e) {
                        continue;
                    }
                    let mut t = *s;
                    if k % 2 == 0 {
                        (t.projectiles, t.n_projectiles) = (q.projectiles, q.n_projectiles);
                    } else {
                        for p in q.projectiles().iter().take((t.projectiles.len() / 2).saturating_sub(t.n_projectiles as usize)) {
                            t.projectiles[t.n_projectiles as usize] = *p;
                            t.n_projectiles += 1;
                        }
                    }
                    match fits(e, &t, w) {
                        Some(first) => look(&t, first, 4),
                        None => passed += 1.0,
                    }
                }
                sum[8] = passed;
                let mut l = sums.lock().unwrap();
                let l = l.entry((w.ticks, w.said as u8)).or_default();
                l.iter_mut().zip(sum).for_each(|(a, b)| *a += b);
            });
        }
    });
    let solving: f64 = sums.lock().unwrap().values().map(|s| s[3] + s[7]).sum();
    marshal::worked::finish();
    let [met, new, old, bytes, us] = marshal::worked::DONE.each_ref().map(|a| a.load(Relaxed));
    println!("{solving:.2} s of solving; {met} settled, {new} written ({bytes} bytes), {old} known already, {:.2} s of writing", us as f64 / 1e6);
    println!("{:>5} {:<12} {:>6} {:>6} {:>6} {:>9} | with other shots {:>6} {:>6} {:>6} {:>9} {:>8}", "ticks", "says", "right", "wrong", "late", "ms each", "right", "wrong", "late", "ms each", "no fit");
    for ((r, k), s) in sums.into_inner().unwrap().iter().rev() {
        let per = |a: usize| 1e3 * s[a + 3] / (s[a] + s[a + 1] + s[a + 2]).max(1.0);
        println!("{r:>5} {:<12} {:>6} {:>6} {:>6} {:>9.2} | {:>23} {:>6} {:>6} {:>9.2} {:>8}", ["worth", "first most", "second most", "first floor", "second floor"][*k as usize], s[0], s[1], s[2], per(0), s[4], s[5], s[6], per(4), s[8]);
    }
}
