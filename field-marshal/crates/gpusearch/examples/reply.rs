//! Where the trees of two ways to search part, position by position: the same position searched line by line, in batches as the core does it, in waves and by
//! both halves together, to as many lines, and by two deep searches to many more.
//!   reply NET.json MAP FIRST_GAME POSITIONS THREADS LINES DEEP_LINES WAY..
//! WAY: `c1` one line after another; `c2048` as many of them waiting at once, up to eight going down as one; `wWIDTH` waves; `jWIDTHm75a1100` both halves
//! (`Joint::as_if`): waves of an M1 Max for 75 ms beside 1,100 picks a millisecond (2,000 while they rest), however many lines that is. Behind it a letter with a number each:
//!   d         that part of the lines (an `e` before the way: as many lines as the last way without one came to)
//!   m         (waves) those of an M1 Max for so many ms and not so many lines
//!   f k i     `WaveHow::fill`, `seq`, `first`
//!   h c g v K E q its `share` in hundredths, `cap`, `grow` and `bold` in tenths, `soon`, `sink` in thousandths, `calm` in hundredths
//!   z l s r t u `JointHow`: exchanges, `core` in hundredths, `step` in hundredths, `grain` in thousandths, `trust` in tenths, y `pays` in hundredths; `b0`: not `hands`; `w0`: not `follows`; `x4096`: so many lines of the core's under way at once; `n64`: `patient`; `G1`: `guess`; `p0`: the core takes nothing over
//!   D M W     `D0`: not `JointHow::direct`, `M0`: not `weighs`; `c2048W250`: `Flow::weighing` from 250 lines on
//!   o         so many batches of the core's half out. TAKES=0.4,0.0007: what one takes in ms and for each of its positions, here on the Neural Engine
//! TOLL=0.19,0.00027: what a wave and each of its new lines cost in ms, here on the live mini; without it an M1 Max.
//! KEPT=4: each way has searched the four positions before it in the game as well, and goes on from there with its tree, as in a match (the deep ones begin anew).
//! DEEP=c3,w16384h2c2g2: the deep searches. SHOW=k: only position k, and what each way has there and down the turns that most lines of the first deep one took.
//! EVEN=1: no deep searches, but for each way and size of position how uneven it is there (below), all positions with 250 lines and more; those of both halves apart.
//! For each way, over the positions down to eight turns from the root that had at least a hundredth of its lines (and 500), each by its part of the lines:
//!   flatters  how much more a turn is worth by its lines than by the answers that the other fighter gives at that position (as often as the other's list says): the
//!             lines of a turn that met worse answers than the usual ones make it look better than it is
//!   uneven    how much better the best turn (of those with a fiftieth of the lines) is than all lines of that fighter on average, both fighters together: a search
//!             that goes where it is best keeps that near 0, whatever the truth is (behind the line: the same of the position itself)
//!   both      what the two fighters' most tried turns are worth together: what one wins the other loses, so more than 0 is what they hope for in vain
//! and against each deep search, at the positions that both have:
//!   hopes     how much more the most tried turns are worth than the deep search says of the same turns
//!   value     how far the position's value is off
//!   away      the part of the lines at other turns
//! and at the position itself, however many lines the way had there: `gives`, how much less than its own choice the deep search thinks of the turn that the way tried
//! most, both fighters together, and `off`, the part of the lines at other turns
use std::collections::HashMap;
use std::sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Mutex};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::turn::RawTurn;
use victris_engine::Engine;
use victris_gpusearch::flow::{self, Flow, FlowHow, Lead};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::tree::NONE;
use victris_gpusearch::wave::{self, WaveHow, Waves};
use victris_gpusearch::Tables;

/// Turns a list's place in the waves' store is counted in.
const ACT_STEP: usize = 8;
struct Spot {
    deep: u32,
    n: u32,
    w: f64,
    v: f64,
    /// turn, lines, sum of results from that fighter's side
    turns: [Vec<(u32, u32, f64)>; 2],
    /// what a pair of turns leads to: lines, value for fighter 0
    kids: Vec<([u16; 2], u32, f64)>,
}
type Seen = HashMap<u64, Spot>;
/// The turn of fighter `x` that most lines took.
fn all_best(p: &Spot, x: usize) -> u32 { p.turns[x].iter().max_by_key(|t| t.1).unwrap().0 }
fn mix(mut h: u64) -> u64 { h = (h ^ h >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93); (h ^ h >> 29).wrapping_mul(0x9fb2_1c65_1e98_df25) ^ h >> 31 }

/// The positions with at least `least` lines, by the turns that lead there. `node`: (parent, pair, lines, results, value), `turns`: of position i, fighter x.
fn seen(n: usize, root: usize, least: u32, node: impl Fn(usize) -> (u32, u32, u32, f64, f64), turns: impl Fn(usize, usize) -> Vec<(u32, u32, f64)>) -> Seen {
    let mut at: Vec<Option<u64>> = vec![None; n];
    let mut all = Seen::new();
    for i in root..n {
        let (parent, pair, lines, w, v) = node(i);
        let mut deep = 0;
        let key = if i == root { 1 } else {
            let Some(up) = (parent != NONE).then(|| at[parent as usize]).flatten() else { continue };
            let p = all.get_mut(&up).unwrap();
            let two = [(pair >> 16) as u16, (pair & 0xffff) as u16];
            p.kids.push((two, lines, (w + v) / (lines + 1) as f64));
            deep = p.deep + 1;
            mix(up ^ mix((p.turns[0][two[0] as usize].0 as u64) << 32 | p.turns[1][two[1] as usize].0 as u64 + 1))
        };
        if lines < least || deep > if least == 250 { 40 } else { 8 } { continue; }
        at[i] = Some(key);
        all.insert(key, Spot { deep, n: lines, w, v, turns: [turns(i, 0), turns(i, 1)], kids: Vec::new() });
    }
    all
}
/// How uneven a position is: how much better the best turn (of those with a fiftieth of the lines) is than all lines of that fighter on average, both together.
fn uneven(p: &Spot) -> f64 {
    [0, 1].map(|x| {
        let mean = |t: &(u32, u32, f64)| t.2 / t.1.max(1) as f64;
        let all: f64 = p.turns[x].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
        p.turns[x].iter().filter(|t| t.1 as f64 >= 0.02 * all).map(mean).fold(-9.0, f64::max) - p.turns[x].iter().map(|t| t.2).sum::<f64>() / all
    }).iter().sum()
}
/// Of the positions with 250 lines, 1,000, 4,000 and so on: how many there are and how uneven.
fn evens(way: &str, half: &str, all: &Seen) {
    let mut bins = [[0f64; 2]; 7];
    for p in all.values() { let b = &mut bins[(((p.n as f64 / 250.0).log2() / 2.0) as usize).min(6)]; *b = [b[0] + 1.0, b[1] + uneven(p)]; }
    // (EVEN=6: and the six where most is lost by it)
    let mut worst: Vec<&Spot> = all.values().collect();
    worst.sort_by(|a, b| (b.n as f64 * uneven(b)).total_cmp(&(a.n as f64 * uneven(a))));
    for p in worst.iter().take(std::env::var("EVEN").unwrap().parse().unwrap_or(0)) {
        println!("  {half}: {} deep, {} lines, uneven {:.4}, value {:+.4}, by itself {:+.4}", p.deep, p.n, uneven(p), p.w / p.n as f64, p.v);
        for x in 0..2 {
            let mut l = p.turns[x].clone();
            l.sort_by_key(|t| std::cmp::Reverse(t.1));
            println!("     fighter {x}: {}", l.iter().take(8).map(|t| format!("{:x} {} at {:+.4}", t.0, t.1, t.2 / t.1.max(1) as f64)).collect::<Vec<_>>().join(", "));
        }
    }
    println!("EVEN {way} {half}: {}", bins.iter().map(|b| format!("{} {:.4}", b[0], b[1] / b[0].max(1.0))).collect::<Vec<_>>().join(" | "));
}
/// What a search saw, as one line for each position, and back: one that does not change from run to run is done once (`CACHE`).
fn save(all: &Seen) -> String {
    let mut out = String::new();
    for (key, p) in all {
        out += &format!("{key} {} {} {} {} {} {} {}", p.deep, p.n, p.w, p.v, p.turns[0].len(), p.turns[1].len(), p.kids.len());
        for t in p.turns.iter().flatten() { out += &format!(" {} {} {}", t.0, t.1, t.2); }
        for k in &p.kids { out += &format!(" {} {} {} {}", k.0[0], k.0[1], k.1, k.2); }
        out += "\n";
    }
    out
}
fn load(text: &str) -> Seen {
    text.lines().map(|l| {
        let mut v = l.split(' ');
        let mut num = || v.next().expect("a number");
        let key = num().parse().unwrap();
        let (deep, n, w, own) = (num().parse().unwrap(), num().parse().unwrap(), num().parse().unwrap(), num().parse().unwrap());
        let long: [usize; 3] = std::array::from_fn(|_| num().parse().unwrap());
        let turns = [0, 1].map(|x| (0..long[x]).map(|_| (num().parse().unwrap(), num().parse().unwrap(), num().parse().unwrap())).collect());
        let kids = (0..long[2]).map(|_| ([num().parse().unwrap(), num().parse().unwrap()], num().parse().unwrap(), num().parse().unwrap())).collect();
        (key, Spot { deep, n, w, v: own, turns, kids })
    }).collect()
}
fn long(len: u32, x: usize) -> usize { (len >> (16 * x) & 0xffff) as usize }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let (map, first, many, threads, lines, long_lines) = (&a[1], n(2), n(3), n(4), n(5) as u32, n(6) as u32);
    let e = Engine::shipped(map);
    let net = PvNet::load(std::path::Path::new(&a[0])).expect("the map's network").widened();
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    // (`before`: the positions that led there, which are searched first)
    let anew = |way: &str, before: &[State], s: &State, lines: u32| -> Seen {
        let all: Vec<&State> = before.iter().chain([s]).collect();
        let kept = !before.is_empty();
        // (what a wave costs in ms, and each of its new lines: an M1 Max, and with TOLL=0.19,0.00027 the live mini)
        let toll: Vec<f64> = std::env::var("TOLL").unwrap_or("0.446,0.000115".into()).split(',').map(|v| v.parse().expect("ms")).collect();
        // (each move's new lines, and those that were kept from the ones before)
        let mut on: Vec<String> = Vec::new();
        let tables = vec![(&net, Tables::new(&e, true).unwrap())];
        let set = |c: char, or: u32| way[1..].split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap());
        let most: u32 = way[1..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
        let lines = lines / set('d', 1);
        let even = std::env::var_os("EVEN").is_some();
        let least = if even { 250 } else { (lines / 100).max(500) };
        if way.starts_with('c') {
            let how = FlowHow { most, kids: 0, walkers: if most == 1 { 1 } else { 6 }, together: if most == 1 { 1 } else { 8 }, ..FlowHow::with_room(if kept { 1_200_000 } else { (lines + lines / 4 + 10_000).min(2_090_000) }) };
            let mut f = Flow::new(flow::Slow::new(tables, &how, 1024.min(most as usize), if most == 1 { 0 } else { 2 }), &how);
            f.weighing(set('W', 0));
            for (k, s) in all.iter().enumerate() {
                if k > 0 && f.advance_to(&e, all[k - 1], s, &cfg) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap() }
                let had = f.visits();
                f.run(lines, None, if most == 1 { 1 } else { 2 }, Some(&Lead { e: &e, cfg: &cfg, root: s, net: None })).unwrap();
                if kept { on.push(format!("{} on {had}", f.visits() - had)); }
            }
            if kept { println!("MOVES {way} tick {}: {}", s.tick, on.join(", ")); }
            let (root, n) = (f.root_at(), f.told().1);
            let (nodes, _, acts, _) = { use victris_gpusearch::flow::Chip; f.chip.tree() };
            let all = seen(n, root, least, |i| { let d = &nodes[i]; (d.parent, d.pair, d.n, d.w as f64, d.v as f64) }, |i, x| acts[nodes[i].acts[x] as usize..][..long(nodes[i].len, x)].iter().map(|a| (a.code, a.n, a.w as f64)).collect());
            if even { evens(way, "core", &all); }
            all
        } else {
            let d = WaveHow::with_room(if kept { 2_000_000 } else { lines + lines / 2 + 100_000 });
            let how = WaveHow { width: most, fill: set('f', 2), cap: set('c', (d.cap * 10.0).round() as u32) as f32 / 10.0, grow: set('g', (d.grow * 10.0).round() as u32) as f32 / 10.0, share: set('h', (d.share * 100.0).round() as u32) as f32 / 100.0, bold: set('v', (d.bold * 10.0) as u32) as f32 / 10.0, calm: set('q', 40) as f32 / 100.0, seq: set('k', 4), first: set('i', 32), soon: set('K', d.soon), sink: set('E', (d.sink * 1000.0).round() as u32) as f32 / 1000.0, ..d };
            let mut w = Waves::new(wave::Slow::new(tables.clone(), &how), &how);
            let mut both;
            let mut theirs = Seen::new();
            let w = if way.starts_with('j') {
                let one = FlowHow { most: set('x', 2048), kids: 0, together: 8, own: if set('p', 1) != 0 { victris_gpusearch::joint::OWN } else { 0 }, ..FlowHow::with_room(if kept { 1_200_000 } else { lines + 100_000 }) };
                let ms = set('m', 75);
                both = Joint::new(Flow::new(flow::Slow::new(tables, &one, one.most as usize / 2, 2), &one), w, JointHow { direct: set('D', 1) != 0, weighs: set('M', 1) != 0, grain: set('r', 20) as f64 / 1000.0, hands: set('b', 1) != 0, follows: set('w', 1) != 0, core: set('l', 97) as f64 / 100.0, pays: set('y', (JointHow::default().pays * 100.0) as u32) as f64 / 100.0, ends: set('e', 15) as f64 * 1e5, patient: set('n', JointHow::default().patient), guess: set('G', 0), step: set('s', 20) as f64 / 100.0, trust: [set('t', 0) as f64 / 10.0, set('u', 0) as f64 / 10.0], ..JointHow::default() });
                both.flow.chip.takes = std::env::var("TAKES").ok().map(|v| { let v: Vec<f64> = v.split(',').map(|x| x.parse().expect("ms")).collect(); [v[0], v[1]] });
                for (k, s) in all.iter().enumerate() {
                    if k > 0 && both.advance_to(&e, all[k - 1], s, &cfg) { both.aim(s, &cfg) } else { both.plant_by(0, s, &cfg, None).unwrap() }
                    both.waves.toll = Some([toll[0], toll[1], ms as f64, 0.0]);
                    both.join(0, s, &cfg, None).unwrap();
                    let had = both.visits();
                    both.as_if(set('z', 15), [set('a', 1100) as f64, 2000.0], set('o', 2) as usize, Some(&Lead { e: &e, cfg: &cfg, root: s, net: None })).unwrap();
                    both.waves.toll = None;
                    on.push(format!("{} on {had}", both.visits().saturating_sub(had)));
                }
                if kept { println!("MOVES {way} tick {}: {}", s.tick, on.join(", ")); }
                let n = both.visits();
                let twice = both.twice();
                let told = both.waves.told();
                println!("JOINT {way}: {:?}, {n} lines, {twice} of them where the other half has more; {} waves, {} of their lines new, {} ended at the core's pairs, {} had no room", both.did, told.waves, told.lines - told.lent, told.lent + told.unpaid, told.stopped);
                // (what comes after the pairs that are the core's stands in its tree)
                let (root, n) = (both.flow.root_at(), both.flow.told().1);
                let (nodes, _, acts, _) = { use victris_gpusearch::flow::Chip; both.flow.chip.tree() };
                theirs = seen(n, root, least, |i| { let d = &nodes[i]; (d.parent, d.pair, d.n, d.w as f64, d.v as f64) }, |i, x| acts[nodes[i].acts[x] as usize..][..long(nodes[i].len, x)].iter().map(|a| (a.code, a.n, a.w as f64)).collect());
                &mut both.waves
            } else {
                let ms = set('m', 0);
                for (k, s) in all.iter().enumerate() {
                    if k > 0 && w.advance_to(&e, all[k - 1], s, &cfg) { w.aim(s, &cfg) } else { w.plant(0, s, &cfg).unwrap() }
                    if ms > 0 { w.toll = Some([toll[0], toll[1], ms as f64, 0.0]); }
                    // (where one answer is forced it may never have so many)
                    w.run(if ms > 0 { 3 * lines } else { lines }, Some(std::time::Instant::now() + std::time::Duration::from_secs(30)), if ms > 0 { 1 } else { 2 }, Some(&Lead { e: &e, cfg: &cfg, root: s, net: None })).unwrap();
                }
                if ms > 0 { println!("WAVES {way}: {} lines in {} waves", w.visits(), w.told().waves); }
                &mut w
            };
            let root = w.at_root() as usize;
            let (nodes, acts, _) = w.sea.tree();
            let mut all = seen(nodes.len(), root, least, |i| { let d = &nodes[i]; (d.parent, d.pair, d.n, d.w as f64, d.v as f64) }, |i, x| acts[nodes[i].at[x] as usize * ACT_STEP..][..long(nodes[i].len, x)].iter().map(|a| (a.code, a.n, a.w as f64)).collect());
            if even { evens(way, "waves", &all); evens(way, "core", &theirs); }
            for (key, p) in theirs {
                if all.get(&key).is_none_or(|q| q.n < p.n) { all.insert(key, p); }
            }
            all
        }
    };
    // CACHE=folder: what the searches that take no part in a test saw is kept there (the deep ones, and today's)
    let cache = std::env::var("CACHE").ok();
    let search = |way: &str, place: usize, (before, s): &(Vec<State>, State), lines: u32| -> Seen {
        let before = if lines == long_lines { &[] } else { &before[..] };
        let after = if before.is_empty() { String::new() } else { format!("-after{}", before.len()) };
        let file = cache.as_ref().filter(|_| way.starts_with('c') || lines == long_lines).map(|c| format!("{c}/{map}-{first}-{place}-{way}-{lines}{after}"));
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) { return load(&text); }
        let all = anew(way, before, s, lines);
        if let Some(f) = file { std::fs::write(f, save(&all)).expect("the folder"); }
        all
    };
    // (from games of a search of 300 lines with itself, one every 20 ticks)
    let kept: usize = std::env::var("KEPT").map_or(0, |v| v.parse().expect("a number"));
    let mut places: Vec<(Vec<State>, State)> = Vec::new();
    for g in first.. {
        if places.len() >= many { break; }
        let mut before: Vec<State> = Vec::new();
        let (mut s, mut rng, mut q) = (e.new_match(9000 + g as i64), Rng::new(177 + g as u64), Search::new(&e, &net, cfg));
        while s.result.is_none() && places.len() < many {
            if s.tick % 20 == 10 && (0..2).all(|x| s.fighters[x].alive && s.fighters[x].state == FState::Idle) { places.push((before[before.len().saturating_sub(kept)..].to_vec(), s)); }
            before.push(s);
            q.clear();
            q.iterate(&s, 300);
            let pair = q.root().map(|l| pick(&l.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng));
            e.step(&mut s, &pair);
        }
    }
    let ways = &a[7..];
    // of each way: weights, flatters, both, and against the deep one: weights, hopes, value, away; positions
    let all = Mutex::new(vec![Vec::<[f64; 12]>::new(); ways.len()]);
    // SHOW=1: only this place, and what each way has there and down the pairs of turns that most lines of the deep search took
    let only = std::env::var("SHOW").ok().map(|v| v.parse::<usize>().expect("a place"));
    // DEEP=c3,w16384h2c2g2: the deep searches. (Not one of the ways: a search is nearest to where it goes itself later on)
    let judges: Vec<String> = std::env::var("DEEP").unwrap_or("c3,w16384h2c2g2".into()).split(',').filter(|v| !v.is_empty()).map(|v| v.into()).collect();
    let next = AtomicUsize::new(only.unwrap_or(0));
    std::thread::scope(|t| {
        for _ in 0..threads {
            t.spawn(|| loop {
                let i = next.fetch_add(1, SeqCst);
                let Some(s) = places.get(i).filter(|_| only.is_none_or(|k| k == i)) else { break };
                let mut deeps: Vec<Seen> = judges.iter().map(|w| search(w, i, s, long_lines)).collect();
                if only.is_some() {
                    let all: Vec<(&str, Seen)> = std::iter::once(("deep", deeps.remove(0))).chain(ways.iter().map(|w| (w.as_str(), search(w, i, s, lines)))).collect();
                    let mut key = 1;
                    for down in 0..5 {
                        let Some(d) = all[0].1.get(&key) else { break };
                        let best = [0, 1].map(|x| *d.turns[x].iter().max_by_key(|t| t.1).unwrap());
                        for (way, tree) in &all {
                            let Some(p) = tree.get(&key) else { println!("{down} {way}: few lines"); continue };
                            println!("{down} {way}: {} lines, value {:+.4}, by itself {:+.4}", p.n, p.w / p.n as f64, p.v);
                            for x in 0..2 {
                                let mut l = p.turns[x].clone();
                                l.sort_by_key(|t| std::cmp::Reverse(t.1));
                                println!("     fighter {x}: {}", l.iter().take(7).map(|t| format!("{:x} {:.3} at {:+.4}", t.0, t.1 as f64 / p.n as f64, t.2 / t.1.max(1) as f64)).collect::<Vec<_>>().join(", "));
                            }
                        }
                        key = mix(key ^ mix((best[0].0 as u64) << 32 | best[1].0 as u64 + 1));
                    }
                    // (and what a deep search with half the lines thinks of the position after each one's most tried turns there)
                    let mut pairs: Vec<[u32; 2]> = Vec::new();
                    for (_, tree) in &all { let p = [0, 1].map(|x| all_best(&tree[&1], x)); for q in [p, [p[0], all_best(&all[0].1[&1], 1)]] { if !pairs.contains(&q) { pairs.push(q); } } }
                    for q in pairs {
                        let mut t = s.1.clone();
                        e.step(&mut t, &q.map(RawTurn::unpack));
                        let say: Vec<String> = judges.iter().map(|w| { let g = anew(w, &[], &t, long_lines / 2); let p = &g[&1]; format!("{w} {:+.4}", p.w / p.n as f64) }).collect();
                        println!("AFTER {:x} {:x}: {}", q[0], q[1], say.join(", "));
                    }
                    break;
                }
                let mut same = lines;
                for (k, way) in ways.iter().enumerate() {
                    let got = search(way.trim_start_matches('e'), i, s, if way.starts_with('e') { same } else { lines });
                    if !way.starts_with('e') { same = got.get(&1).map_or(0, |p| p.n); }
                    // (with all deep searches, and with each of them alone)
                    let mut sums = vec![[0f64; 13]; judges.len() + 1];
                    for (key, p) in &got {
                        let part = p.n as f64;
                        let mut both = 0.0;
                        let (mut flatters, mut by) = (0.0, 0.0);
                        let best = [0, 1].map(|x| *p.turns[x].iter().max_by_key(|t| t.1).unwrap());
                        for x in 0..2 {
                            let side = [1.0, -1.0][x];
                            both += best[x].2 / best[x].1.max(1) as f64;
                            for (i, t) in p.turns[x].iter().enumerate().filter(|t| t.1.1 as f64 > 0.05 * part) {
                                let (mut worth, mut known) = (0.0, 0.0);
                                for (two, _, v) in p.kids.iter().filter(|k| k.0[x] as usize == i) {
                                    let often = p.turns[1 - x][two[1 - x] as usize].1 as f64;
                                    worth += often * v * side;
                                    known += often;
                                }
                                if known > 0.5 * part {
                                    flatters += t.1 as f64 * (t.2 / t.1 as f64 - worth / known);
                                    by += t.1 as f64;
                                }
                            }
                        }
                        for sum in &mut sums {
                            for (s, v) in sum.iter_mut().zip([part, part * flatters / by.max(1.0), part * both]) { *s += v; }
                        }
                        let uneven = uneven(p);
                        for sum in &mut sums { sum[11] += part * uneven; if *key == 1 { sum[12] = uneven; } }
                        for (j, d) in deeps.iter().enumerate().filter(|_| *key == 1).map(|(j, d)| (j, &d[&1])) {
                            let (mut gives, mut off) = (0.0, 0.0);
                            for x in 0..2 {
                                let mean = |t: &(u32, u32, f64)| t.2 / t.1.max(1) as f64;
                                let own = d.turns[x].iter().max_by_key(|t| t.1).unwrap();
                                gives += d.turns[x].iter().find(|t| t.0 == best[x].0 && t.1 > 0).map_or(0.05, |t| (mean(own) - mean(t)).max(0.0));
                                off += 0.5 - 0.5 * p.turns[x].iter().map(|t| (t.1 as f64 / part).min(d.turns[x].iter().find(|u| u.0 == t.0).map_or(0.0, |u| u.1 as f64) / d.n as f64)).sum::<f64>();
                            }
                            for k in [0, j + 1] { for (s, v) in sums[k][8..].iter_mut().zip([1.0, gives, off]) { *s += v; } }
                        }
                        for (j, deep) in deeps.iter().enumerate() {
                        let Some(d) = deep.get(key).filter(|d| d.n > p.n) else { continue };
                        let mut hopes = 0.0;
                        let mut away = 0.0;
                        for x in 0..2 {
                            let there = |c: u32| d.turns[x].iter().find(|t| t.0 == c).map_or((0.0, 0.0), |t| (t.1 as f64, t.2));
                            let (n, w) = there(best[x].0);
                            hopes += best[x].2 / best[x].1.max(1) as f64 - if n > 0.0 { w / n } else { [1.0, -1.0][x] * d.v };
                            away += 0.5 - 0.5 * p.turns[x].iter().map(|t| (t.1 as f64 / part).min(there(t.0).0 / d.n as f64)).sum::<f64>();
                        }
                        for k in [0, j + 1] {
                            for (s, v) in sums[k][3..].iter_mut().zip([part, part * hopes, part * (p.w / part - d.w / d.n as f64).abs(), part * away, 1.0]) { *s += v; }
                        }
                        }
                    }
                    let rows: Vec<[f64; 12]> = sums.iter().map(|sum| [sum[0], sum[1] / sum[0], sum[2] / sum[0], sum[3], sum[4] / sum[3], sum[5] / sum[3], sum[6] / sum[3], sum[7], sum[9] / sum[8], sum[10] / sum[8], sum[11] / sum[0], sum[12]]).collect();
                    let mut all = all.lock().unwrap();
                    all[k].push(rows[0]);
                    for (j, r) in rows.iter().enumerate() {
                    let by = if j == 0 { String::new() } else { format!("|{}", judges[j - 1]) };
                    println!("PLACE {i} tick {} {way}{by}: flatters {:+.4} both {:+.4} hopes {:+.4} value {:.4} away {:.3} ({} positions, {} lines) gives {:.4} off {:.3} uneven {:.4} {:.4}", s.1.tick, r[1], r[2], r[4], r[5], r[6], r[7], got[&1].n, r[8], r[9], r[10], r[11]);
                    }
                }
            });
        }
    });
    for (k, way) in ways.iter().enumerate() {
        let all = &all.lock().unwrap()[k];
        let of = |j: usize| { let n = all.len() as f64; let m = all.iter().map(|r| r[j]).sum::<f64>() / n; (m, 1.96 * all.iter().map(|r| (r[j] - m).powi(2)).sum::<f64>().sqrt() / n) };
        let f = |j: usize| { let (m, e) = of(j); format!("{m:+.4} +-{e:.4}") };
        println!("WAY {map} {way}: flatters {}, both {}; hopes {}, value {}, away {}; gives {}, off {}; uneven {}, {}", f(1), f(2), f(4), f(5), f(6), f(8), f(9), f(10), f(11));
    }
}
