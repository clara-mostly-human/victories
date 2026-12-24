//! The kernels' functions as C++ against the engine: every position after a turn, every input of the
//! network and every list of turns, over whole games of drawn turns on each map.

use victris_engine::dice::Rng;
use victris_engine::dodge::{feet, ways_past};
use victris_engine::geom::{chebyshev, DIR_VEC, P};
use victris_engine::pvnet::{class_of, encode, turns_full, Inputs, Pass, PvNet, CLASSES, DODGE, IN, INTO};
use victris_engine::state::Projectile;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::corenet::{half, whole};
use victris_gpusearch::{cpu, GAims, Tables, BOARD, CAPIN, LISTS, OUT, REACH};

fn as_the_engine(map: &str) {
    let e = Engine::shipped(map);
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened();
    assert!(cpu::sizes_agree(), "a struct is laid out otherwise in C++");
    let mut t = Tables::new(&e, true).unwrap();
    t.told = true;
    let (rows, first) = (t.rows(&net), &net.w[net.layout().t1..]);
    let mut rng = Rng::new(77);
    let (mut buf, mut p, mut x) = (Vec::new(), Pass::default(), Inputs::default());
    let (mut ticks, mut shots, mut blasts, mut thrown, mut added, mut fewer, mut dodged, mut other) = (0, 0, 0, 0, 0, Vec::new(), 0, 0);
    for g in 0..60 {
        let mut s = e.new_match(g as i64);
        // whose knowledge the game is (two games in three): what it has not seen for how long goes with every position
        if g % 9 < 6 {
            s.since = victris_engine::state::Since::new(g % 2);
        }
        // most games start in the middle: any tiles, hp and tick
        if g % 3 > 0 {
            let floor: Vec<_> = e.map.floor_tiles().collect();
            for f in &mut s.fighters {
                (f.pos, f.hp) = (floor[rng.below(floor.len())], 1 + rng.below(130) as i32);
            }
            if s.fighters[0].pos == s.fighters[1].pos {
                continue;
            }
            if g % 3 == 2 {
                s.tick = 150 + rng.below(440) as i32;
                for i in 0..e.map.pads.len() {
                    s.pads[i].respawn_tick = s.tick + rng.below(200) as i32;
                }
                s.zone_radius = victris_engine::step::zone_radius_at(&e.rules, &e.map, s.tick - 1);
            }
        }
        // what may be aimed at out of sight, how much of the shots past corners, and the bits of `pvnet::REACH`, `pvnet::WHOLE`, `pvnet::DODGE` and `pvnet::INTO`
        let blind = [[Some([rng.below(21) as i32, rng.below(21) as i32]), if g % 2 == 0 { Some(s.fighters[0].pos) } else { None }, None], [None; 3]];
        let corner = [(g % 4) as u8 + 4 * (g / 4 % 4) as u8 + DODGE * (g % 5 > 0) as u8 + INTO * (g % 3 > 0) as u8, 3 - (g % 2) as u8 + 4 * (g / 2 % 4) as u8 + DODGE + INTO * (g / 2 % 2) as u8];
        let aims = GAims::new(&blind, corner);
        let bold = rng.unit();
        while s.result.is_none() {
            ticks += 1;
            let from = t.pack(&s).unwrap();
            let (idx, val, cnt) = cpu::encode(&t, &[from]);
            // (the GPU's way: what hangs on tiles alone comes from rows added up beforehand)
            t.sums = true;
            let (sidx, sval, scnt) = cpu::encode(&t, &[from]);
            t.sums = false;
            // (the way of the threads on the processor's cores: all of a board's inputs in a row)
            let boards = cpu::boards(&t, &[from]);
            let mut out = vec![0f32; 2 * OUT];
            let (mut pair, mut lists) = ([RawTurn::IDLE; 2], Vec::new());
            for f in 0..2 {
                encode(&e, &s, f, &mut x);
                let (all, few) = (f * CAPIN..f * CAPIN + cnt[f] as usize, f * CAPIN..f * CAPIN + scnt[f] as usize);
                // (the kernels list them in an order of their own)
                let sorted = |idx: &[u16], val: &[f32]| {
                    let mut l: Vec<(u16, u32)> = idx.iter().zip(val).map(|(i, v)| (*i, v.to_bits())).collect();
                    l.sort();
                    l
                };
                let (have, want) = (sorted(&idx[all.clone()], &val[all.clone()]), sorted(&x.idx[..x.n], &x.val[..x.n]));
                assert!(have == want, "{map} game {g} tick {} view {f}: other inputs\n  only here {:?}\n  only there {:?}", s.tick, have.iter().filter(|i| !want.contains(i)).collect::<Vec<_>>(), want.iter().filter(|i| !have.contains(i)).collect::<Vec<_>>());
                let mut row = vec![0u16; BOARD];
                (0..x.n).for_each(|i| row[x.idx[i] as usize] = half(x.val[i]));
                let have = &boards[f * BOARD..][..BOARD];
                assert!(have == row, "{map} game {g} tick {} view {f}: other inputs in a row, {:?}", s.tick, (0..BOARD).filter(|&i| have[i] != row[i]).map(|i| (i, have[i], row[i])).collect::<Vec<_>>());
                let layer = |idx: &[u16], val: &[f32]| {
                    let mut z = vec![0f32; net.h1];
                    for (&i, x) in idx.iter().zip(val) {
                        let row = if (i as usize) < IN { &first[i as usize * net.h1..] } else { &rows[(i as usize - IN) * net.h1..] };
                        z.iter_mut().zip(row).for_each(|(z, w)| *z += x * w);
                    }
                    z
                };
                let (a, b) = (layer(&idx[all.clone()], &val[all]), layer(&sidx[few.clone()], &sval[few]));
                assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-3), "{map} game {g} tick {} view {f}: the added-up rows give another first layer", s.tick);
                net.forward(&x, &mut p);
                out[f * OUT] = p.g;
                out[f * OUT + 1..][..CLASSES].copy_from_slice(&p.logits);
                turns_full(&e, &s, f, &blind[f], corner[f], &mut buf);
                if corner[f] & 3 > 2 {
                    turns_full(&e, &s, f, &blind[f], corner[f] - 1, &mut fewer);
                    thrown += buf.len() - fewer.len();
                }
                if corner[f] & (3 << 2) != 0 {
                    turns_full(&e, &s, f, &blind[f], corner[f] & 3, &mut fewer);
                    added += buf.iter().filter(|t| !fewer.contains(t)).count();
                }
                let attacks: Vec<RawTurn> = buf.iter().filter(|t| t.attack != RawTurn::IDLE.attack).copied().collect();
                pair[f] = if !attacks.is_empty() && rng.unit() < bold { attacks[rng.below(attacks.len())] } else { buf[rng.below(buf.len())] };
                lists.push(buf.clone());
            }
            let (codes, priors, n) = cpu::lists(&t, &[from], &aims, &out, 0.05);
            // the same by the kinds of turn, and what the lists say of the same numbers as half floats
            let said: Vec<u16> = out.iter().map(|v| half(*v)).collect();
            let near: Vec<f32> = said.iter().map(|h| whole(*h)).collect();
            let ((acts, m), (hcodes, hpriors, _)) = (cpu::lists_by_kind(&t, &[from], &aims, &said, 0.05), cpu::lists(&t, &[from], &aims, &near, 0.05));
            for f in 0..2 {
                assert_eq!(m[f], n[f], "{map} game {g} tick {} fighter {f}", s.tick);
                for i in 0..n[f] as usize {
                    let (a, code, prior) = (acts[f * LISTS + i], hcodes[f * LISTS + i], hpriors[f * LISTS + i]);
                    // (turns whose shares differ by less than the sums are right may stand in either order)
                    let same = a.code == code || (0..n[f] as usize).any(|k| hcodes[f * LISTS + k] == a.code && (hpriors[f * LISTS + k] - prior).abs() < 1e-6);
                    assert!((a.prior - prior).abs() < 1e-6 && same && a.n == 0 && a.w == 0.0, "{map} game {g} tick {} fighter {f} turn {i}: {:?} v {:?} {prior}", s.tick, a, RawTurn::unpack(code));
                    other += (a.code != code) as usize;
                }
                // the shares as `offers::read_by` works them out, the largest first
                let kinds: Vec<usize> = lists[f].iter().map(class_of).collect();
                let raw: Vec<f32> = kinds.iter().map(|k| out[f * OUT + 1 + k] - (kinds.iter().filter(|o| *o == k).count() as f32).ln()).collect();
                let top = raw.iter().copied().fold(f32::MIN, f32::max);
                let mut raw: Vec<f32> = raw.iter().map(|v| (v - top).exp()).collect();
                if let Some(out) = if corner[f] & DODGE != 0 { ways_past(&e, &s, f, corner[f] & INTO != 0) } else { None } {
                    let saved: f32 = lists[f].iter().zip(&raw).filter(|(t, _)| out[feet(t)]).map(|(_, v)| v).sum();
                    if saved > 1e-6 * raw.iter().sum::<f32>() {
                        raw.iter_mut().zip(&lists[f]).filter(|(_, t)| !out[feet(t)]).for_each(|(v, _)| *v = 0.0);
                        dodged += 1;
                    }
                }
                let sum: f32 = raw.iter().sum();
                let mut want: Vec<(u32, f32)> = lists[f].iter().zip(&raw).map(|(t, v)| (t.pack().unwrap(), 0.95 * v / sum + 0.05 / raw.len() as f32)).collect();
                want.sort_by(|a, b| b.1.total_cmp(&a.1));
                let have: Vec<(u32, f32)> = (0..n[f] as usize).map(|i| (codes[f * LISTS + i], priors[f * LISTS + i])).collect();
                assert_eq!(want.len(), have.len(), "{map} game {g} tick {} fighter {f}", s.tick);
                for (w, h) in want.iter().zip(&have) {
                    // (turns with the same share may stand in either order)
                    let same = w.0 == h.0 || want.iter().any(|o| o.0 == h.0 && (o.1 - w.1).abs() < 1e-6);
                    assert!((w.1 - h.1).abs() < 1e-5 && same, "{map} game {g} tick {} fighter {f}: {:?} {} v {:?} {}", s.tick, RawTurn::unpack(w.0), w.1, RawTurn::unpack(h.0), h.1);
                }
            }
            let next = cpu::step(&t, &[from], &[pair.map(|t| t.pack().unwrap())])[0];
            e.step(&mut s, &pair);
            if let Err(why) = t.told_same(&next, &s) {
                panic!("{map} game {g} tick {}: {why}\n turns {pair:?}", s.tick);
            }
            shots = shots.max(s.n_projectiles);
            blasts = blasts.max(s.n_areas);
        }
    }
    println!("{map}: {ticks} ticks, up to {shots} shots and {blasts} blasts in the air; {thrown} times a throw at a fighter out of sight on offer; {added} turns by the wider lists; {dodged} times out of the way of a shot; {other} turns in another order by their kinds");
    assert!(dodged > 60, "{map}: only {dodged} times a shot to get out of the way of");
    assert!(added > 150, "{map}: only {added} turns by the wider lists; {dodged} times out of the way of a shot");
    assert!(thrown > 200 || map == "arena-21", "{map}: a throw at a fighter out of sight was on offer only {thrown} times");
    assert!(ticks > 2000 && shots >= 3 && blasts >= 1, "{map}: {ticks} ticks, {shots} shots, {blasts} blasts are too few to show much");
}

/// Shots from any tile in any direction, six at a time, until all have ended: more ways to meet a wall than whole games have.
fn shots_as_the_engine(map: &str) {
    let e = Engine::shipped(map);
    let mut t = Tables::new(&e, false).unwrap();
    let gun = t.rules.kind_of[0] as usize;
    let floor: Vec<_> = e.map.floor_tiles().collect();
    let (mut rng, mut ticks, mut bounces) = (Rng::new(5), 0, 0);
    for g in 0..4000 {
        let mut s = e.new_match(g);
        for f in &mut s.fighters {
            f.pos = floor[rng.below(floor.len())];
        }
        if s.fighters[0].pos == s.fighters[1].pos {
            continue;
        }
        for k in 0..6 {
            let from = floor[rng.below(floor.len())];
            let far = [2, 6, 12, REACH][rng.below(4)];
            let to = [0, 1].map(|x| from[x] + rng.below(2 * far as usize + 1) as i32 - far);
            if to == from {
                continue;
            }
            s.projectiles[s.n_projectiles as usize] = Projectile {
                id: k, owner: (k % 2) as u8, attack: gun as u8, origin: from, target: to, traveled: 0, max_travel: victris_engine::step::UNLIMITED_TRAVEL as i32, pos: from,
                exact_pos: from.map(|v| v * victris_engine::geom::SUB as i32), speed: t.rules.aspeed[gun], damage: t.rules.ad[gun], bounces_left: rng.below(4) as i32,
            };
            s.n_projectiles += 1;
        }
        for _ in 0..40 {
            if s.n_projectiles == 0 || s.result.is_some() {
                break;
            }
            ticks += 1;
            let from = t.pack(&s).unwrap();
            let next = cpu::step(&t, &[from], &[[RawTurn::IDLE.pack().unwrap(); 2]])[0];
            let old = s;
            e.step(&mut s, &[RawTurn::IDLE; 2]);
            bounces += s.projectiles().iter().filter(|p| p.traveled == 0).count();
            if let Err(why) = t.same(&next, &s) {
                panic!("{map}, shots {g}, tick {}: {why}\n from {:?}", s.tick, old.projectiles());
            }
        }
    }
    println!("{map}: {ticks} ticks of made-up shots, {bounces} thrown back by a wall");
    assert!(bounces > 10_000);
}

/// A shot ahead of the other fighter that gets there off a wall aims at a point up to 30 tiles off the tile that the step leads to (`offers::lead_turns`, `shot_aim_off_wall`).
/// Where the other steps onto the same tile, both stay where they are, and the point may be 31 tiles off: the kernels have to know that direction too.
#[test]
fn a_stopped_step_shoots_as_in_the_engine() {
    for map in ["arena-21", "columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let mut t = Tables::new(&e, true).unwrap();
        let (mut s, gun, mut far) = (e.new_match(1), t.rules.kind_of[0] as u8, 0);
        let floor: Vec<_> = e.map.floor_tiles().collect();
        let from_to = |to: P, way: usize| Some([0, 1].map(|x| to[x] - DIR_VEC[way][x])).filter(|p| !e.map.is_wall(*p) && !e.map.step_blocked(*p, way as u8));
        for (i, (to, at)) in floor.iter().flat_map(|a| floor.iter().map(move |b| (*a, *b))).enumerate() {
            // (one in 29 of them, the same every time)
            let Some(aim) = (i % 29 == 0).then(|| e.map.shot_aim_off_wall(to, at, t.rules.aspeed[gun as usize])).flatten().filter(|a| chebyshev(*a, to) == 30) else { continue };
            for way in 0..8 {
                // the step comes from the far side of the aim, and the other from anywhere else
                let Some(own) = from_to(to, way).filter(|p| chebyshev(*p, aim) == 31) else { continue };
                let Some((back, other)) = (0..8).filter(|b| *b != way).find_map(|b| Some((b, from_to(to, b)?))) else { continue };
                (s.fighters[0].pos, s.fighters[1].pos) = (own, other);
                let pair = [RawTurn::step(way as u8).with_attack(gun, aim), RawTurn::step(back as u8)];
                let (from, mut next) = (t.pack(&s).unwrap(), s);
                e.step(&mut next, &pair);
                let got = cpu::step(&t, &[from], &[pair.map(|t| t.pack().unwrap())])[0];
                if let Err(why) = t.same(&got, &next) {
                    panic!("{map}: {why}\n fighters on {own:?} and {other:?}, turns {pair:?}");
                }
                assert_eq!(t.pack(&next).unwrap(), got, "{map}: packed otherwise");
                far += next.projectiles().iter().any(|p| chebyshev(p.origin, p.target) == 31) as usize;
            }
        }
        println!("{map}: {far} shots 31 tiles off");
        assert!(far > 1000, "{map}: only {far} shots 31 tiles off");
    }
}

/// The M4 and M5 compile a whole number's `/` and `%` by a constant that is no power of two wrong (Metal, macOS 26), so the kernels count along instead.
#[test]
fn no_kernel_divides_a_whole_number_by_such_a_constant() {
    let mut bad = Vec::new();
    for (file, text) in [("gs.h", include_str!("../src/gs.h")), ("net.metal", include_str!("../src/net.metal")), ("lists.metal", include_str!("../src/lists.metal")), ("batch.h", include_str!("../src/batch.h")), ("batch.metal", include_str!("../src/batch.metal"))] {
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            for (at, _) in code.match_indices(['/', '%']) {
                let number = code[at + 1..].trim_start_matches(['=', ' ']);
                let digits = number.len() - number.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                // (`2.0f` is no whole number)
                if number[digits..].starts_with('.') { continue; }
                if number[..digits].parse::<u32>().is_ok_and(|n| !n.is_power_of_two()) { bad.push(format!("{file}:{}: {}", i + 1, line.trim())); }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn shots_fly_on_arena_as_in_the_engine() {
    shots_as_the_engine("arena-21");
}
#[test]
fn shots_fly_on_columns_as_in_the_engine() {
    shots_as_the_engine("columns-21");
}
#[test]
fn shots_fly_on_pillars_as_in_the_engine() {
    shots_as_the_engine("pillars-21");
}
#[test]
fn arena_is_as_the_engine_plays_it() {
    as_the_engine("arena-21");
}
#[test]
fn columns_is_as_the_engine_plays_it() {
    as_the_engine("columns-21");
}
#[test]
fn pillars_is_as_the_engine_plays_it() {
    as_the_engine("pillars-21");
}
