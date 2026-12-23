//! laidcheck: what `marshal::laidon` plays in a list of positions with shots in the air.
//!
//!   laidcheck SOLVED.store SOLVED.store.gives LIST.jsonl [--least 5] [--family SOLVED.store.kin]
//!
//! LIST: lines with map, state and seat x. A line of output for each: what is played and what it is said to give up, and which
//! turn the answers alone (without the numbers) say, then how many were found and the time a lookup takes.

use marshal::family::FamilyBook;
use marshal::laidon::{ask, known, GivesBook};
use marshal::session::turn_json;
use marshal::solved::Book;
use std::time::Instant;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let least = args.iter().position(|a| a == "--least").map_or(5, |i| args[i + 1].parse().expect("--least TICKS"));
    let (book, gives) = (Book::open(&args[0], least, 7).expect("the store"), GivesBook::open(&args[1]).expect("the numbers"));
    let engines: Vec<Engine> = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| Engine::shipped(m)).collect();
    let kin = args.iter().position(|a| a == "--family").map(|i| FamilyBook::open(&args[i + 1]).expect("--family FILE"));
    let (mut n, mut with, mut without) = (0, 0, 0);
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    let (mut took, mut took_known) = (Vec::new(), Vec::new());
    let (mut outs, mut outs_less, mut moves_out, mut safes) = (0, 0, 0, 0);
    for l in std::fs::read_to_string(&args[2]).expect("the list").lines() {
        let v: serde_json::Value = serde_json::from_str(l).expect("a line");
        let e = engines.iter().find(|e| Some(e.map.name.as_str()) == v["map"].as_str()).expect("a map of ours");
        let s = marshal::situation::from_json(e, &v["state"]).expect("a situation");
        let x = v["x"].as_u64().unwrap_or(0) as usize;
        let t0 = Instant::now();
        let l = ask(e, &s, x, &book, Some(&gives), kin.as_ref(), &[], 0.5);
        took.push(t0.elapsed().as_secs_f64() * 1e6);
        let old = ask(e, &s, x, &book, None, None, &[], 0.5);
        n += 1;
        if let Some(l) = &l {
            *by.entry(format!("{:?}", l.kin)).or_default() += v["n"].as_u64().unwrap_or(1) as usize;
        }
        with += l.is_some() as usize;
        without += old.is_some() as usize;
        let t0 = Instant::now();
        let k = known(e, &s, x, &book, &gives, kin.as_ref());
        took_known.push(t0.elapsed().as_secs_f64() * 1e6);
        let (sure, safe) = k.as_ref().map_or((Vec::new(), Vec::new()), |k| (k.out(0.5, 1).into_iter().map(|(m, hp)| (m, hp, k.moves[m].ticks)).collect(), k.safe(0.5).to_vec()));
        outs += sure.iter().any(|m| m.2 >= least) as usize;
        outs_less += !sure.is_empty() as usize;
        moves_out += sure.len();
        safes += !safe.is_empty() as usize;
        let safe: Vec<_> = safe.iter().map(|(t, p)| (turn_json(s.tick, t, e), p)).collect();
        println!("{}", serde_json::json!({ "g": v["g"], "x": x, "out": sure, "safe": safe, "worth": k.as_ref().map(|k| k.worth), "turn": l.map(|l| turn_json(s.tick, &l.turn, e)), "hp": l.map(|l| l.hp), "depth": l.map(|l| l.depth), "of": l.map(|l| format!("{:?}", l.of)), "kin": l.map(|l| format!("{:?}", l.kin)), "least": l.map(|l| l.least), "most": l.and_then(|l| l.most), "answers_alone": old.map(|l| turn_json(s.tick, &l.turn, e)) }));
    }
    took.sort_by(f64::total_cmp);
    eprintln!("answered by whose answer (each position as often as its line says it was met, `n`): {by:?}");
    if n > 0 {
        took_known.sort_by(f64::total_cmp);
        eprintln!("moves that give up more than 0.5 hp for sure: in {outs} positions ({outs_less} with those priced over fewer than {least} ticks), {moves_out} moves; turns that together give up no more for sure in {safes}; {:.0} microseconds in the middle, {:.0} at 9 of 10", took_known[n / 2], took_known[n * 9 / 10]);
        eprintln!("{n} positions, {with} answered, {without} by the answers alone; a lookup {:.0} microseconds in the middle, {:.0} at 9 of 10", took[n / 2], took[n * 9 / 10]);
    }
}
