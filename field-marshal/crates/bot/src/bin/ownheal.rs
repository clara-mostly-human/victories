//! ownheal: does a side know that an opponent out of its sight is probably healing? One line a turn out of sight of the lesson games:
//! what it believed, what was true (the other side's own lesson of that tick), the network's value and its search's, the result.
//!   ownheal MAP NET OUT DIR...
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::map::PadKind;
use victris_engine::ownlog::{Game, NO_TURN};
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    writeln!(out, "game me tick hidden kind my_hp their_hp true_hp near_last near_true near_me free_true free_seen q v v_true z").unwrap();
    let d = |a: [i32; 2], b: [i32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    let mut once = HashSet::new();
    for dir in &a[3..] {
        let mut games: Vec<Game> = std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "own"))
            .flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).filter(|g| once.insert(g.id)).collect();
        // (how long ago each thing was seen, which the networks are told since Dec 23)
        games.iter_mut().for_each(|g| g.with_since(&e));
        let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| loop {
            let Some(g) = games.get(next.fetch_add(1, Relaxed)) else { break };
            let at: HashMap<(i32, u8), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me), i)).collect();
            let mut o = String::new();
            for r in &g.recs {
                let me = r.me as usize;
                let Some((seen, last)) = r.last_seen else { continue };
                let Some(t) = at.get(&(r.tick, 1 - r.me)).map(|i| &g.recs[*i].s) else { continue };
                let (them, sign) = (1 - me, if me == 0 { 1.0 } else { -1.0 });
                // the nearest health pad that is there: as believed, from where it was last seen; in truth, from where it stands
                let near = |s: &victris_engine::State, p: [i32; 2]| e.map.pads.iter().enumerate().filter(|(i, k)| k.kind == PadKind::Health && s.pads[*i].available).map(|(_, k)| d(k.pos, p)).min().unwrap_or(99);
                let free = |s: &victris_engine::State| e.map.pads.iter().enumerate().filter(|(i, k)| k.kind == PadKind::Health && s.pads[*i].available).count();
                // the truth: this side's own fighter as it knows it, the other's as the other knows it, the pads as the other knows them
                let mut truth = r.s;
                truth.fighters[them] = t.fighters[them];
                truth.pads = t.pads;
                truth.since.other = r.tick as i16;
                let v = |s| net.eval(&e, s).v0 * sign;
                o += &format!("{} {me} {} {} {} {} {} {} {} {} {} {} {} {:.4} {:.4} {:.4} {}\n", g.id, r.tick, r.tick - seen, r.kind, r.s.fighters[me].hp, r.s.fighters[them].hp,
                    t.fighters[them].hp, near(&r.s, last), near(t, t.fighters[them].pos), near(&r.s, r.s.fighters[me].pos), free(t), free(&r.s),
                    if r.kind == NO_TURN { 9.0 } else { r.q.map_or(9.0, |q| q * sign) }, v(&r.s), v(&truth), g.z as f32 * sign);
            }
            lines.lock().unwrap().push(o);
        }); });
        for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
    }
}
