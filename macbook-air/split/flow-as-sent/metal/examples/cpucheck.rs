//! The kernels' functions as C++ against the Rust engine, on positions of random and of searched-looking play:
//!   cpucheck MAP NET.json GAMES
use victris_engine::pvnet::{encode, turns_full, Inputs, Pass, PvNet};
use victris_engine::pvsearch::Rng;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::{cpu, GAims, GPos, Tables, CAPIN, LISTS, OUT};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    assert!(cpu::sizes_agree(), "a struct is laid out otherwise in C++");
    let (e, net, games) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap(), a[2].parse::<usize>().unwrap());
    let t0 = std::time::Instant::now();
    let mut t = Tables::new(&e, true).unwrap();
    println!("tables in {:.2} s", t0.elapsed().as_secs_f64());
    let wide = net.widened();
    let (rows, first) = (t.rows(&wide), &wide.w[wide.layout().t1..]);
    let mut rng = Rng::new(77);
    let (mut buf, mut p, mut x) = (Vec::new(), Pass::default(), Inputs::default());
    let (mut ticks, mut most, mut lists, mut ends, mut worst) = (0usize, [0usize; 4], 0usize, 0usize, 0f32);
    let (mut fewer, mut fewest) = (0usize, 0usize);
    for g in 0..games {
        let mut s = e.new_match(g as i64);
        // a start anywhere in a game: any tiles, hp, tick
        if g % 3 > 0 {
            let floor: Vec<_> = e.map.floor_tiles().collect();
            for f in 0..2 { s.fighters[f].pos = floor[rng.below(floor.len())]; s.fighters[f].hp = 1 + rng.below(130) as i32; }
            if s.fighters[0].pos == s.fighters[1].pos { continue; }
            if g % 3 == 2 { s.tick = 150 + rng.below(440) as i32; for i in 0..e.map.pads.len() { s.pads[i].respawn_tick = s.tick + rng.below(200) as i32; } s.zone_radius = victris_engine::step::zone_radius_at(&e.rules, &e.map, s.tick - 1); }
        }
        // what may be aimed at out of sight, and how much of the corner shots: as the live bots have it, and without
        let blind = [[Some([rng.below(21) as i32, rng.below(21) as i32]), if g % 2 == 0 { Some(s.fighters[0].pos) } else { None }, None], [None; 3]];
        let corner = [(g % 3) as u8, 2];
        let aims = GAims::new(&blind, corner);
        let bold = rng.unit();
        while s.result.is_none() {
            ticks += 1;
            let from = t.pack(&s).unwrap();
            let mut pair = [RawTurn::IDLE; 2];
            let (idx, val, cnt) = cpu::encode(&t, &[from]);
            // the same first layer when what hangs on tiles alone comes from the added-up rows
            t.sums = true;
            let (short, sval, scnt) = cpu::encode(&t, &[from]);
            t.sums = false;
            for f in 0..2 {
                let row = |i: usize| if i < victris_engine::pvnet::IN { &first[i * wide.h1..][..wide.h1] } else { &rows[(i - victris_engine::pvnet::IN) * wide.h1..][..wide.h1] };
                let sum = |idx: &[u16], val: &[f32]| { let mut z = vec![0f32; wide.h1]; for (i, x) in idx.iter().zip(val) { for (z, w) in z.iter_mut().zip(row(*i as usize)) { *z += x * w; } } z };
                let (a, b) = (sum(&idx[f * CAPIN..][..cnt[f] as usize], &val[f * CAPIN..][..cnt[f] as usize]), sum(&short[f * CAPIN..][..scnt[f] as usize], &sval[f * CAPIN..][..scnt[f] as usize]));
                fewer += scnt[f] as usize;
                fewest = fewest.max(scnt[f] as usize);
                assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-3), "the added-up rows give another first layer: tick {} view {f}", s.tick);
            }
            let mut out = vec![0f32; 2 * OUT];
            let mut want = Vec::new();
            for f in 0..2 {
                encode(&e, &s, f, &mut x);
                let n = cnt[f] as usize;
                assert!(n == x.n && idx[f * CAPIN..][..n] == x.idx[..n] && val[f * CAPIN..][..n] == x.val[..n], "inputs differ: tick {} view {f}\n{:?}\n{:?}\n{:?}\n{:?}", s.tick, &idx[f * CAPIN..][..n], &x.idx[..x.n], &val[f * CAPIN..][..n], &x.val[..x.n]);
                most[3] = most[3].max(n);
                net.forward(&x, &mut p);
                out[f * OUT] = p.g;
                out[f * OUT + 1..][..68].copy_from_slice(&p.logits);
                turns_full(&e, &s, f, &blind[f], corner[f], &mut buf);
                most[2] = most[2].max(buf.len());
                lists += buf.len();
                want.push(buf.clone());
                let pushy: Vec<usize> = (0..buf.len()).filter(|&i| buf[i].attack != RawTurn::IDLE.attack).collect();
                pair[f] = if !pushy.is_empty() && rng.unit() < bold { buf[pushy[rng.below(pushy.len())]] } else { buf[rng.below(buf.len())] };
            }
            let (codes, priors, n) = cpu::lists(&t, &[from], &aims, &out, 0.05);
            for f in 0..2 {
                // the engine's shares, in the order of the shares (the search's own reckoning, `lists_at`)
                let kinds: Vec<usize> = want[f].iter().map(victris_engine::pvnet::class_of).collect();
                let numbers: Vec<f32> = kinds.iter().map(|k| out[f * OUT + 1 + k] - (kinds.iter().filter(|o| *o == k).count() as f32).ln()).collect();
                let top = numbers.iter().copied().fold(f32::MIN, f32::max);
                let raw: Vec<f32> = numbers.iter().map(|v| (v - top).exp()).collect();
                let total: f32 = raw.iter().sum();
                let mut list: Vec<(u32, f32)> = want[f].iter().zip(&raw).map(|(t, r)| (t.pack().unwrap(), 0.95 * r / total + 0.05 / want[f].len() as f32)).collect();
                list.sort_by(|a, b| b.1.total_cmp(&a.1));
                let got = (&codes[f * LISTS..][..n[f] as usize], &priors[f * LISTS..][..n[f] as usize]);
                assert!(list.len() == got.0.len(), "tick {} fighter {f}: {} turns, not {}", s.tick, got.0.len(), list.len());
                for (i, w) in list.iter().enumerate() {
                    worst = worst.max((w.1 - got.1[i]).abs());
                    assert!((w.1 - got.1[i]).abs() < 1e-5 && (w.0 == got.0[i] || list.iter().zip(got.1).any(|(l, _)| l.0 == got.0[i] && (l.1 - w.1).abs() < 1e-6)), "tick {} fighter {f} turn {i}: {:?} {} v {:?} {}", s.tick, RawTurn::unpack(w.0), w.1, RawTurn::unpack(got.0[i]), got.1[i]);
                }
            }
            let next: Vec<GPos> = cpu::step(&t, &[from], &[[pair[0].pack().unwrap(), pair[1].pack().unwrap()]]);
            let was = s;
            e.step(&mut s, &pair);
            if let Err(w) = t.same(&next[0], &s) { panic!("game {g} tick {}: {w}\n from {:?}\n shots {:?}\n turns {pair:?}", was.tick, was.fighters, was.projectiles()); }
            // the position played on in the kernels' form is the one packed afresh
            let fresh = t.pack(&s).unwrap();
            assert!(fresh.s[..fresh.n_shot as usize] == next[0].s[..fresh.n_shot as usize] && fresh.f == next[0].f && fresh.a[..fresh.n_area as usize] == next[0].a[..fresh.n_area as usize], "packed otherwise");
            most[0] = most[0].max(s.n_projectiles as usize);
            most[1] = most[1].max(s.n_areas as usize);
        }
        ends += 1;
    }
    println!("{}: {ends} games, {ticks} ticks: every position after a turn, every input and every turn list as in the Rust engine (shares off by at most {worst:.1e}); at most {} shots and {} blasts in the air, {} turns a list ({:.1} on average), {} inputs a view at most, {:.1} on average and {fewest} at most with the added-up rows", a[0], most[0], most[1], most[2], lists as f64 / ticks as f64 / 2.0, most[3], fewer as f64 / ticks as f64 / 2.0);
}
