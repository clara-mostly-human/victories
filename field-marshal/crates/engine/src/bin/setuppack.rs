//! Packs a file of winning setups (`setuppack`) and holds the pack against the file.
//!
//! setuppack MAP SETUPS.jsonl OUT.pack

use std::hint::black_box;
use std::time::Instant;
use victris_engine::setupbook::Book;
use victris_engine::setuppack::Pack;
use victris_engine::state::{FState, NO_BUFF};
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&args[0]);
    let text = std::fs::read_to_string(&args[1]).expect("the setups");
    let (pack, refused) = Pack::new(&e, &text);
    let bytes = pack.to_bytes(&e);
    std::fs::write(&args[2], &bytes).expect("the pack");
    let t = Instant::now();
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[2]).unwrap()).expect("the pack again");
    println!("{} setups in {:.1} MB, read in {:.0} ms; {} lines not used {:?}", pack.len(), bytes.len() as f64 / 1e6, t.elapsed().as_secs_f64() * 1e3, refused.len(), refused.first());
    let (book, _) = Book::read(&e, &text);
    println!("the file has {}", book.lines);
    // positions near setups: a line's tiles, turned or not, and waits drawn so that many are on
    let lines: Vec<serde_json::Value> = text.lines().step_by(3).map(|l| serde_json::from_str(l).unwrap()).collect();
    let mut dice = 5u64;
    let mut below = |n: usize| {
        dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((dice >> 33) % n as u64) as usize
    };
    let states: Vec<_> = (0..400_000).map(|_| {
        let l = &lines[below(lines.len())];
        let (x, y, swap) = (below(2) == 0, below(2) == 0, below(2));
        let at = |k: &str| {
            let v = |i: usize| l[k][i].as_i64().unwrap() as i32;
            [if x { e.map.w - 1 - v(0) } else { v(0) }, if y { e.map.h - 1 - v(1) } else { v(1) }]
        };
        let mut s = e.new_match(0);
        s.tick = 50;
        for (i, k) in [(swap, "me"), (1 - swap, "them")] {
            let f = &mut s.fighters[i];
            f.pos = at(k);
            let mut wait = |most: usize| if below(2) == 0 { if i == swap { 0 } else { most as i32 } } else { below(most + 1) as i32 };
            (f.cd_move, f.cd_dash) = (wait(1), wait(11));
            for (k, most) in book.weapons().iter().zip([6, 12, 14]) {
                f.cd_attack[*k] = wait(most);
            }
            if below(5) == 0 {
                (f.state, f.state_end) = (FState::Stunned, 50 + below(3) as i32);
            }
            f.power_until = if below(3) == 0 { 49 + below(20) as i32 } else { NO_BUFF };
        }
        s
    }).collect();
    let mut on = 0;
    for s in &states {
        for x in 0..2 {
            let (old, new) = (book.on(s, x), pack.on(s, x));
            assert_eq!(old.map(|o| o.entry.net), new.map(|o| pack.win(o).net), "{:?}", s.fighters);
            on += new.is_some() as usize;
        }
    }
    println!("{} questions, one is on in {on}: the pack says what the file says", 2 * states.len());
    let time = |name: &str, ask: &dyn Fn(&victris_engine::State, usize) -> bool| {
        let t = Instant::now();
        states.iter().for_each(|s| (0..2).for_each(|x| {
            black_box(ask(s, x));
        }));
        println!("{name}: {:.0} ns a question", t.elapsed().as_nanos() as f64 / (2 * states.len()) as f64);
    };
    time("the file's lines", &|s, x| book.on(s, x).is_some());
    time("the pack", &|s, x| pack.on(s, x).is_some());
}
