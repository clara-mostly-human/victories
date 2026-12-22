//! fogplay MAP STARTS GAMES.txt BOOK.json MODE THREADS OUT [OPPONENT] : real positions played on by our bot in both seats, each seeing only its own view.
//! MODE bb: both blind; bt: our seat blind, the other told where we stand; tb: the other way round. STARTS as `startplay`. Kind 3 only.
//! Row: name tick kind seat 0 0 result 0 0 0 0 0 0 0 0 0 0 0 (as startplay's), then ticks. Goes on after the rows OUT has.
use marshal::arena::play_from;
use marshal::policy::Playbook;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::{azdata::GameLog, Engine};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    std::env::set_var("ARENA_ORACLE", "T");
    let mut e = Engine::shipped(&a[0]);
    e.rules.limits.tick_ms *= 1000; e.rules.limits.match_budget_ms *= 1000;
    let logs = GameLog::read_all(&std::fs::read(format!("{}.az", a[1])).unwrap());
    let who: std::collections::HashMap<String, String> = std::fs::read_to_string(&a[2]).unwrap().lines().map(|l| { let w: Vec<&str> = l.split(' ').collect(); (w[0].into(), w[2].into()) }).collect();
    let had: std::collections::HashSet<String> = std::fs::read_to_string(&a[6]).unwrap_or_default().lines().map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" ")).collect();
    let list: Vec<Vec<String>> = std::fs::read_to_string(format!("{}.txt", a[1])).unwrap().lines().map(|l| l.split(' ').map(str::to_string).collect::<Vec<_>>())
        .filter(|l| l[2] == "3" && a.get(7).map_or(true, |o| who.get(&l[6]) == Some(o)) && !had.contains(&format!("{} {}", l[6], l[1]))).collect();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let mut blind = Playbook::from_json("blind", &v); blind.name = "blind".into();
    let mut told = Playbook { tree_pv_fog_ticks: 100_000, ..blind.clone() }; told.name = "T".into();
    let (ours, theirs) = match a[4].as_str() { "bb" => (&blind, &blind), "bt" => (&blind, &told), _ => (&told, &blind) };
    let (next, out) = (AtomicUsize::new(0), std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[6]).unwrap()));
    std::thread::scope(|s| for _ in 0..a[5].parse::<usize>().unwrap() { s.spawn(|| loop {
        let Some(l) = list.get(next.fetch_add(1, Relaxed)) else { break };
        let (g, t, f): (usize, usize, usize) = (l[0].parse().unwrap(), l[1].parse().unwrap(), l[3].parse().unwrap());
        let mut log = GameLog { seed: logs[g].seed, z: 0, ticks: Vec::new() };
        let mut b = Vec::new(); logs[g].write(&mut b); log.ticks = GameLog::read_all(&b).pop().unwrap().ticks; log.ticks.truncate(t);
        let books = if f == 0 { [Some(ours), Some(theirs)] } else { [Some(theirs), Some(ours)] };
        let r = play_from(&e, log.seed, books, Some(&log));
        let z = match r.winner { None => 0, Some(w) if w == f => 1, _ => -1 };
        writeln!(out.lock().unwrap(), "{} {t} 3 {f} 0 0 {z} 0 0 0 0 0 0 0 0 0 0 0 {} {}", l[6], r.ticks, r.mismatches).unwrap();
    }); });
}
