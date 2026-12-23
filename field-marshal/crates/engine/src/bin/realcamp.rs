//! realcamp MAP OUT NETS LIST: in real games, every turn at which a health pad is out or comes back within 20 ticks and one fighter (the holder) is nearer
//! to it: how soon it comes (0: it is out), how far both are, what the holder is missing, the result for the holder and each network's value for it.
//! For grading only: does a network see what a pad about to come back is worth to the one who stands by it?
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let nets: Vec<PvNet> = a[2].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let list = std::fs::read_to_string(&a[3]).unwrap();
    let files: Vec<&str> = list.lines().collect();
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| while let Some(f) = files.get(next.fetch_add(1, Relaxed)) {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let Some(end) = &r.result else { continue };
        let z = match end.winner { Some(1) => 1.0f32, Some(2) => -1.0, _ => 0.0 };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut k = [Since::new(0), Since::new(1)];
        let (mut o, mut ev) = (String::new(), Vec::new());
        let id: String = std::path::Path::new(f).file_name().unwrap().to_string_lossy().chars().filter(|c| c.is_ascii_digit()).take(7).collect();
        let d = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            for x in 0..2 { k[x].look(&e.rules, &e.map, s.tick, p[x], Some(p[1 - x])); }
            for (i, pd) in e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == PadKind::Health) {
                let left = if s.pads[i].available { 0 } else { s.pads[i].respawn_tick - s.tick };
                let (a, b) = (d(p[0], pd.pos), d(p[1], pd.pos));
                if left > 20 || a == b || a.min(b) > 4 { continue; }
                let x = (b < a) as usize;
                let sign = if x == 0 { 1.0 } else { -1.0 };
                let mut q = s;
                q.since = k[x];
                o += &format!("{id} {} {left} {} {} {} {} {} {}", s.tick, a.min(b), a.max(b), e.rules.max_hp - s.fighters[x].hp, s.fighters[x].hp - s.fighters[1 - x].hp, can_see(&e.rules, &e.map, p[0], p[1]) as u8, z * sign);
                for n in &nets { o += &format!(" {:.4}", n.eval(e, &q).v0 * sign); }
                o.push('\n');
            }
            e.step_events(&mut s, &t.turns, &mut ev);
        }
        lines.lock().unwrap().push(o);
    }); });
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).unwrap());
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
}
