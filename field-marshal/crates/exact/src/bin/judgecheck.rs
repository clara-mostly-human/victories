//! judgecheck DIR LIST [--ticks N] [--secs S] [--every K] [--cells]: the exact solver of the layers in DIR, with what it counts at its last tick, against itself with every
//! shortcut off, on turns of recorded games (LIST as for `threelayers`). --cells: the games of the last tick against the engine too.

use victris_engine::replay::parse_replay;
use victris_engine::Engine;
use victris_exact::layers::Layers;
use victris_exact::Exact;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: f64| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (ticks, secs) = (number("--ticks", 2.0) as u32, number("--secs", 20.0));
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", 3).unwrap();
    Exact::check_last_ticks(args.iter().any(|a| a == "--cells"));
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let lines: Vec<&str> = list.lines().step_by(number("--every", 1.0) as usize).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all = std::sync::Mutex::new((0, 0, 0, 0.0f32));
    std::thread::scope(|sc| (0..number("--threads", 4.0) as usize).for_each(|_| {
        sc.spawn(|| while let Some(line) = lines.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let f: Vec<&str> = line.split('\t').collect();
            let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
            let mut s = r.engine.new_match(r.seed);
            let mut turns = r.ticks.iter().map(|t| t.turns);
            while s.tick < tick && s.result.is_none() {
                l.e.step(&mut s, &turns.next().unwrap());
            }
            let v = l.check(&s, x, ticks, secs);
            let mut all = all.lock().unwrap();
            match v {
                [Some(a), Some(b)] => {
                    (all.0, all.3) = (all.0 + 1, all.3.max((a - b).abs()));
                    if (a - b).abs() > 0.02 {
                        all.1 += 1;
                        println!("{line}: {a:.3}, with no shortcuts {b:.3}");
                    }
                }
                _ => all.2 += 1,
            }
        });
    }));
    let (done, wrong, late, most) = *all.lock().unwrap();
    println!("{ticks} ticks: {done} positions, {wrong} differ by over 0.02 hp, {most:.3} at most, {late} not done in time");
}
