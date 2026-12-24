//! The learning network's arithmetic: the slopes the trainer follows are the true slopes of its
//! loss, saved games replay to the positions they were played from, every turn the search may
//! play has its own kind, the map's mirror images are the same game, and the search keeps its
//! tree from one tick to the next.

use victris_engine::dice::Rng;
use victris_engine::observe::can_see;
use victris_engine::offers::Offers;
use victris_engine::plain::Plain;
use victris_engine::pvnet::{act, class_of, encode, layout, turns, turns_full, Inputs, Pass, PvNet, CLASSES, IN, IN_OLD, IN_RING};
use victris_engine::{Engine, RawTurn, State};

fn random_net(seed: u64) -> PvNet {
    let mut net = PvNet::blank("columns-21", 24, 12, seed);
    let mut rng = Rng::new(seed + 7);
    for w in net.w.iter_mut() {
        *w += (rng.unit() as f32 - 0.5) * 0.5;
    }
    net
}

/// The positions of a random game and the turns played there.
fn random_game(e: &Engine, seed: u64, max_ticks: i32) -> Vec<(State, [RawTurn; 2])> {
    let (mut rng, mut s, mut buf, mut game) = (Rng::new(seed), e.new_match(seed as i64), Vec::new(), Vec::new());
    while s.result.is_none() && s.tick < max_ticks {
        let pair = [0, 1].map(|x| {
            turns(e, &s, x, &mut buf);
            buf[rng.below(buf.len())]
        });
        game.push((s, pair));
        e.step(&mut s, &pair);
    }
    game
}

#[test]
fn every_turn_has_its_own_kind() {
    let e = Engine::shipped("columns-21");
    let mut rng = Rng::new(3);
    let mut s = e.new_match(5);
    let mut buf = Vec::new();
    let mut seen_kinds = [false; CLASSES];
    while s.result.is_none() && s.tick < 300 {
        let mut pair = [RawTurn::IDLE; 2];
        for x in 0..2 {
            turns(&e, &s, x, &mut buf);
            let mut used = [false; CLASSES];
            for t in &buf {
                let c = class_of(t);
                assert!(!used[c], "two turns of kind {c} at tick {}", s.tick);
                used[c] = true;
                seen_kinds[c] = true;
            }
            pair[x] = buf[rng.below(buf.len())];
        }
        e.step(&mut s, &pair);
    }
    let kinds = seen_kinds.iter().filter(|k| **k).count();
    assert!(kinds >= 17, "the game offered only {kinds} kinds of turn");
}

#[test]
fn the_inputs_stay_in_range_and_few() {
    let e = Engine::shipped("columns-21");
    let positions: Vec<State> = (0..4).flat_map(|seed| random_game(&e, 60 + seed, 400)).map(|p| p.0).collect();
    let mut x = Inputs::default();
    let mut most = 0;
    for s in &positions {
        for f in 0..2 {
            encode(&e, s, f, &mut x);
            most = most.max(x.n);
            let mut seen = vec![false; IN];
            for k in 0..x.n {
                let i = x.idx[k] as usize;
                assert!(i < IN && !seen[i], "input {i} given twice or out of range");
                seen[i] = true;
                assert!(x.val[k].abs() <= 1.5, "input {i} = {}", x.val[k]);
            }
        }
    }
    println!("{} positions, at most {most} of {IN} inputs set", positions.len());
    assert!(most < 150);
}

#[test]
fn a_pass_in_blocks_is_the_plain_pass_to_the_last_bit() {
    // `PvNet::forward` works a layer through in blocks of units; a unit's sum must still be its
    // bias and then each input times its weight, added in the order the inputs come
    let e = Engine::shipped("columns-21");
    let mut rng = Rng::new(3);
    for (h1, h2) in [(64usize, 32usize), (24, 12), (37, 13), (128, 128)] {
        let mut net = PvNet::blank("columns-21", h1, h2, 5 + h1 as u64);
        for w in net.w.iter_mut() {
            *w += (rng.unit() as f32 - 0.5) * 0.7;
        }
        let l = net.layout();
        let w = &net.w;
        let game = random_game(&e, 40 + h1 as u64, 60);
        let (mut x, mut p) = (Inputs::default(), Pass::default());
        for (s, _) in &game {
            for f in 0..2 {
                encode(&e, s, f, &mut x);
                net.forward(&x, &mut p);
                let mut z1: Vec<f32> = w[l.b1..l.b1 + h1].to_vec();
                for k in 0..x.n {
                    for j in 0..h1 {
                        z1[j] += x.val[k] * w[l.t1 + x.idx[k] as usize * h1 + j];
                    }
                }
                let mut z2: Vec<f32> = w[l.b2..l.b2 + h2].to_vec();
                for i in 0..h1 {
                    for j in 0..h2 {
                        z2[j] += act(z1[i]) * w[l.t2 + i * h2 + j];
                    }
                }
                let mut numbers: Vec<f32> = w[l.pb..l.pb + CLASSES].to_vec();
                for j in 0..h2 {
                    for c in 0..CLASSES {
                        numbers[c] += act(z2[j]) * w[l.tp + j * CLASSES + c];
                    }
                }
                let bits = |v: &[f32]| v.iter().map(|a| a.to_bits()).collect::<Vec<u32>>();
                assert_eq!(bits(&p.z1[..h1]), bits(&z1), "first layer, {h1} and {h2} units");
                assert_eq!(bits(&p.z2[..h2]), bits(&z2), "second layer, {h1} and {h2} units");
                assert_eq!(bits(&p.logits), bits(&numbers), "turn numbers, {h1} and {h2} units");
                // the two halves of a pass, as the search takes them, are the whole pass
                let mut q = Pass::default();
                net.hidden(&x, &mut q);
                assert_eq!(q.g.to_bits(), p.g.to_bits());
                net.numbers(&mut q);
                assert_eq!(bits(&q.logits), bits(&p.logits));
            }
        }
    }
}

fn older_net(seed: u64, h1: usize, h2: usize) -> PvNet {
    let mut rng = Rng::new(seed);
    let w = (0..layout(IN_OLD, h1, h2).len).map(|_| (rng.unit() as f32 - 0.5) * 0.6).collect();
    PvNet { map: "columns-21".to_string(), n_in: IN_OLD, h1, h2, w }
}

#[test]
fn the_walls_three_tiles_from_the_opponent_are_inputs_and_older_networks_read_as_before() {
    let e = Engine::shipped("columns-21");
    let wall = |p: [i32; 2]| p[0] < 0 || p[1] < 0 || p[0] >= e.map.w || p[1] >= e.map.h || e.map.is_wall(p);
    let old = older_net(9, 24, 12);
    let wide = old.widened();
    assert_eq!((old.n_in, wide.n_in, wide.w.len()), (IN_OLD, IN, layout(IN, 24, 12).len));
    // saved and read back, each keeps its own number of inputs
    let dir = std::env::temp_dir();
    for (net, name) in [(&old, "pvnet-older.json"), (&wide, "pvnet-wider.json")] {
        let path = dir.join(format!("{}-{name}", std::process::id()));
        net.save(&path, &serde_json::json!({})).unwrap();
        let back = PvNet::load(&path).expect("the saved network does not load");
        std::fs::remove_file(&path).ok();
        assert_eq!((back.n_in, &back.w), (net.n_in, &net.w));
    }
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    let (mut positions, mut ring_seen, mut far_only) = (0, 0, 0);
    for seed in 0..6 {
        let game = random_game(&e, 80 + seed, 300);
        for (s, _) in &game {
            for f in 0..2 {
                encode(&e, s, f, &mut x);
                // the older inputs first and unchanged in number, the ring after them
                assert!((0..x.n0).all(|k| (x.idx[k] as usize) < IN_OLD) && (x.n0..x.n1).all(|k| (IN_OLD..IN_RING).contains(&(x.idx[k] as usize))) && (x.n1..x.n).all(|k| (x.idx[k] as usize) >= IN_RING));
                // the ring is exactly the walls at three tiles from the opponent
                let o = s.fighters[1 - f].pos;
                let mut ring = 0;
                for wy in -3i32..=3 {
                    for wx in -3i32..=3 {
                        if wx.abs().max(wy.abs()) == 3 && wall([o[0] + wx, o[1] + wy]) {
                            ring += 1;
                        }
                    }
                }
                assert_eq!(x.n1 - x.n0, ring, "tick {}: {} ring inputs for {ring} walls three tiles from the opponent", s.tick, x.n1 - x.n0);
                if ring > 0 {
                    ring_seen += 1;
                    // a wall the push can reach that the older inputs did not show at all
                    let near = (-2i32..=2).any(|wy| (-2i32..=2).any(|wx| wall([o[0] + wx, o[1] + wy])));
                    far_only += !near as u32;
                }
                // the older network reads the position from the older inputs alone, in plain arithmetic
                let l = old.layout();
                old.forward(&x, &mut p);
                for j in 0..old.h1 {
                    let mut z = old.w[l.b1 + j];
                    for k in 0..x.n0 {
                        z += x.val[k] * old.w[l.t1 + x.idx[k] as usize * old.h1 + j];
                    }
                    assert_eq!(z.to_bits(), p.z1[j].to_bits(), "unit {j} of the older network");
                }
            }
            // made wider it still reads every position the same, to the last bit
            let (a, b) = (old.eval(&e, s), wide.eval(&e, s));
            assert_eq!(a.v0.to_bits(), b.v0.to_bits());
            assert!(a.logits.iter().flatten().zip(b.logits.iter().flatten()).all(|(u, v)| u == v));
            positions += 1;
        }
    }
    println!("{positions} positions; walls three tiles from the opponent in {ring_seen} views, in {far_only} of them none nearer");
    assert!(ring_seen > 100 && far_only > 10);
}

#[test]
fn how_soon_a_pad_appears_is_an_input_and_networks_made_before_it_read_as_before() {
    let e = Engine::shipped("arena-21");
    // a network with the inputs networks had before the pads' last-ticks inputs
    let mut rng = Rng::new(31);
    let w = (0..layout(IN_RING, 24, 12).len).map(|_| (rng.unit() as f32 - 0.5) * 0.6).collect();
    let ring = PvNet { map: "arena-21".to_string(), n_in: IN_RING, h1: 24, h2: 12, w };
    let wide = ring.widened();
    assert_eq!((wide.n_in, wide.w.len()), (IN, layout(IN, 24, 12).len));
    let path = std::env::temp_dir().join(format!("{}-pvnet-ring.json", std::process::id()));
    ring.save(&path, &serde_json::json!({})).unwrap();
    let back = PvNet::load(&path).expect("the saved network does not load");
    std::fs::remove_file(&path).ok();
    assert_eq!((back.n_in, &back.w), (IN_RING, &ring.w));
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    let (mut positions, mut soon_seen) = (0, 0);
    for seed in 0..4 {
        let game = random_game(&e, 60 + seed, 300);
        for (s, _) in &game {
            for f in 0..2 {
                encode(&e, s, f, &mut x);
                // the new inputs come last, and say exactly how soon each pad that is not out appears
                let dense = x.dense();
                for (i, _) in e.map.pads.iter().enumerate() {
                    let left = (s.pads[i].respawn_tick - s.tick).max(0);
                    let (short, long) = if s.pads[i].available { (0.0, 0.0) } else { ((10 - left).max(0) as f32 / 10.0, (40 - left).max(0) as f32 / 40.0) };
                    assert_eq!((dense[IN_RING + 2 * i], dense[IN_RING + 2 * i + 1]), (short, long), "tick {} pad {i}", s.tick);
                    soon_seen += (short > 0.0) as u32;
                }
                // the network made before them reads the position from the inputs before them alone
                let l = ring.layout();
                ring.forward(&x, &mut p);
                for j in 0..ring.h1 {
                    let mut z = ring.w[l.b1 + j];
                    for k in 0..x.n1 {
                        z += x.val[k] * ring.w[l.t1 + x.idx[k] as usize * ring.h1 + j];
                    }
                    assert_eq!(z.to_bits(), p.z1[j].to_bits(), "unit {j} of the network made before the new inputs");
                }
            }
            // made wider it still reads every position the same, to the last bit
            let (a, b) = (ring.eval(&e, s), wide.eval(&e, s));
            assert_eq!(a.v0.to_bits(), b.v0.to_bits());
            assert!(a.logits.iter().flatten().zip(b.logits.iter().flatten()).all(|(u, v)| u == v));
            positions += 1;
        }
    }
    println!("{positions} positions; a pad within 10 ticks of appearing in {soon_seen} views");
    assert!(soon_seen > 50);
}

#[test]
fn the_search_can_lead_its_shots_and_expects_the_other_fighter_to() {
    use victris_engine::geom::chebyshev;
    use victris_engine::rules::AttackKind;
    use victris_engine::turn::{AttackIn, TargetIn};
    let e = Engine::shipped("columns-21");
    let net = random_net(31);
    let shot = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap() as u8;
    let aim = |t: &RawTurn| match t.attack {
        AttackIn::Named { attack, target: TargetIn::Tile(p) } if attack == shot => Some(p),
        _ => None,
    };
    let (mut searched, mut with_leads, mut leads_tried, mut moved_on, mut stood) = (0, 0, 0, 0, 0);
    for seed in 0..10 {
        for (s, _) in random_game(&e, 200 + seed, 300).iter().skip(3).step_by(5) {
            // (out of sight shots go elsewhere: the next test)
            if !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                continue;
            }
            searched += 1;
            // before them every shot is aimed at the tile the other fighter stands on
            let mut search = Plain::new(&e, &net, s, Offers::default());
            search.run(300, false);
            for x in 0..2 {
                assert!(search.root().turns[x].iter().all(|a| aim(&a.turn()).is_none_or(|p| p == s.fighters[1 - x].pos)));
            }
            search.run(500, true);
            let root = search.root().turns.clone();
            for x in 0..2 {
                let list: Vec<(RawTurn, u32)> = root[x].iter().map(|a| (a.turn(), a.n)).collect();
                assert_eq!(list.iter().map(|a| a.1).sum::<u32>(), 800);
                assert!((root[x].iter().map(|a| a.prior).sum::<f32>() - 1.0).abs() < 1e-3);
                let at = s.fighters[1 - x].pos;
                let leads: Vec<(RawTurn, u32)> = list.iter().filter(|a| aim(&a.0).is_some_and(|p| p != at)).copied().collect();
                if leads.is_empty() {
                    continue;
                }
                with_leads += 1;
                for (i, a) in list.iter().enumerate() {
                    assert!(list[..i].iter().all(|b| b.0 != a.0), "a turn is in the list twice");
                }
                // the other fighter's turns here: can it move this tick?
                let can_move = root[1 - x].iter().any(|a| a.turn().mv != RawTurn::IDLE.mv || a.turn().dash != RawTurn::IDLE.dash);
                stood += !can_move as u32;
                for (turn, n) in &leads {
                    let p = aim(turn).unwrap();
                    // aimed at a tile the other fighter can get to: a step off, or as far as a dash goes
                    assert!(chebyshev(p, at) <= if can_move { e.rules.dash_distance } else { 1 } && !e.map.is_wall(p), "aim {p:?} with the other fighter at {at:?}");
                    // a copy of a shot at the other fighter that is in the list
                    let direct = RawTurn { attack: AttackIn::Named { attack: shot, target: TargetIn::Tile(at) }, ..*turn };
                    assert!(list.iter().any(|b| b.0 == direct));
                    // and the engine fires it: the shot's cooldown starts
                    let mut pair = [RawTurn::IDLE; 2];
                    pair[x] = *turn;
                    let mut after = *s;
                    e.step(&mut after, &pair);
                    assert!(after.fighters[x].cd_attack[shot as usize] > 0 || after.result.is_some(), "the engine did not fire {turn:?}");
                    leads_tried += (*n > 0) as u32;
                }
                // the tree moves on under a lead shot as under any turn
                if let Some((lead, _)) = leads.iter().filter(|l| l.1 > 0).max_by_key(|l| l.1) {
                    let mut again = Plain::new(&e, &net, s, Offers::default());
                    again.run(800, true);
                    let other = again.best(1 - x);
                    let pair = if x == 0 { [*lead, other] } else { [other, *lead] };
                    if again.advance(&pair) {
                        moved_on += 1;
                        let kept = again.root().n;
                        again.run(300, true);
                        assert_eq!(again.root().n, kept + 300);
                        assert_eq!(again.root().turns[0].iter().map(|a| a.n).sum::<u32>(), kept + 300);
                    }
                }
            }
        }
    }
    println!("{searched} positions searched; lead shots in {with_leads} turn lists ({stood} with the other fighter unable to move this tick), {leads_tried} of them tried, the tree moved on under one {moved_on} times");
    assert!(with_leads >= 20 && leads_tried >= 50 && moved_on >= 3 && stood >= 3);
}

#[test]
fn the_search_can_shoot_into_the_lanes_of_a_fighter_out_of_sight() {
    use victris_engine::rules::AttackKind;
    use victris_engine::turn::AttackIn;
    let net = random_net(37);
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let shot = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        let shoots = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == shot);
        let open: Vec<[i32; 2]> = (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).filter(|p| !e.map.is_wall(*p)).collect();
        let (mut dark, mut added, mut no_line, mut far) = (0, 0, 0, 0);
        for k in 0..160usize {
            let (a, b) = (open[k * 37 % open.len()], open[(k * 101 + 13) % open.len()]);
            if a == b || can_see(&e.rules, &e.map, a, b) {
                continue;
            }
            dark += 1;
            let mut s = e.new_match(k as i64);
            (s.fighters[0].pos, s.fighters[1].pos) = (a, b);
            if k % 4 == 3 {
                s.fighters[1].cd_attack[shot] = 5;
            }
            let mut search = Plain::new(&e, &net, &s, Offers::default());
            search.run(300, true);
            for x in 0..2 {
                let with: Vec<RawTurn> = search.root().turns[x].iter().map(|a| a.turn()).collect();
                assert_eq!(search.root().turns[x].iter().map(|a| a.n).sum::<u32>(), 300);
                let mut list = Vec::new();
                turns_full(&e, &s, x, &[], Offers::default().bits(), &mut list);
                if s.fighters[x].cd_attack[shot] > 0 {
                    assert_eq!(with.len(), list.len(), "{map}: more turns with an empty gun");
                    continue;
                }
                let mut theirs = Vec::new();
                turns(&e, &s, 1 - x, &mut theirs);
                theirs.retain(|t| t.attack == AttackIn::None);
                for (i, t) in with.iter().enumerate() {
                    assert!(!with[..i].contains(t), "{map}: a turn is in the list twice");
                    if !shoots(t) || list.contains(t) {
                        continue;
                    }
                    added += 1;
                    no_line += list.iter().all(|u| !shoots(u) || u.mv != t.mv || u.dash != t.dash) as u32;
                    far += (victris_engine::geom::chebyshev(a, b) > e.rules.sight_radius) as u32;
                    let hits = theirs.iter().any(|u| {
                        let (mut pair, mut n, mut to) = ([*t; 2], s, s);
                        (pair[x], pair[1 - x]) = (RawTurn::IDLE, *u);
                        e.step(&mut to, &pair);
                        n.fighters[1 - x].pos = to.fighters[1 - x].pos;
                        (pair[x], pair[1 - x]) = (*t, RawTurn::IDLE);
                        e.step(&mut n, &pair);
                        (0..20).for_each(|_| if n.result.is_none() && n.fighters[1 - x].hp == s.fighters[1 - x].hp { e.step(&mut n, &[RawTurn::IDLE; 2]); });
                        n.fighters[1 - x].hp < s.fighters[1 - x].hp
                    });
                    assert!(hits, "{map}: {t:?} from {:?} at {:?} hits none of its turns", s.fighters[x].pos, s.fighters[1 - x].pos);
                }
            }
        }
        println!("{map}: {dark} pairs out of sight; {added} shots into lanes, {no_line} after a step with no shot in the list, {far} further off than sight goes");
        assert!(dark > 40 && added > 300 && no_line > 50 && far > 50);
    }
}

/// The other fighter, out of sight, can neither step nor dash for as long as a shot flies: then each shot either hits it where it stands or never does, and the
/// shots of one step must have their shares by just that.
#[test]
fn shots_out_of_sight_have_their_shares_by_their_odds_to_hit() {
    use victris_engine::rules::AttackKind;
    use victris_engine::turn::AttackIn;
    let net = random_net(41);
    let wide = Offers::default().even_root;
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let shot = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        let open: Vec<[i32; 2]> = (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).filter(|p| !e.map.is_wall(*p)).collect();
        let mut seen = 0;
        for k in 0..160usize {
            let (a, b) = (open[k * 37 % open.len()], open[(k * 101 + 13) % open.len()]);
            if a == b || can_see(&e.rules, &e.map, a, b) {
                continue;
            }
            let mut s = e.new_match(k as i64);
            (s.fighters[0].pos, s.fighters[1].pos) = (a, b);
            (s.fighters[1].cd_move, s.fighters[1].cd_dash) = (20, 20);
            // its hp after so many ticks in which it stands there
            let hp = |t: RawTurn, ticks: usize| {
                let mut n = s;
                e.step(&mut n, &[t, RawTurn::IDLE]);
                (1..ticks).for_each(|_| if n.result.is_none() { e.step(&mut n, &[RawTurn::IDLE; 2]); });
                n.fighters[1].hp
            };
            let mut search = Plain::new(&e, &net, &s, Offers::default());
            search.run(300, true);
            let acts = &search.root().turns[0];
            let shoots = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == shot);
            let step = |t: &RawTurn| RawTurn { attack: AttackIn::None, ..*t };
            let mut done: Vec<RawTurn> = Vec::new();
            for t in acts.iter().map(|a| a.turn()).filter(shoots) {
                if done.contains(&step(&t)) {
                    continue;
                }
                done.push(step(&t));
                let (mut hit, mut miss, mut late) = (Vec::new(), Vec::new(), false);
                for a in acts.iter().filter(|a| shoots(&a.turn()) && step(&a.turn()) == step(&t)) {
                    let hits = [8, 9].map(|ticks| hp(a.turn(), ticks) < hp(step(&t), ticks));
                    late |= hits[0] != hits[1];
                    if hits[0] { hit.push(a.prior) } else { miss.push(a.prior) }
                }
                // (the odds look eight ticks ahead: one that arrives just after that counts or not)
                if late || hit.is_empty() || miss.is_empty() {
                    continue;
                }
                seen += 1;
                let flat = wide / (hit.len() + miss.len()) as f32;
                let ratio = ((1.0 - wide) / hit.len() as f32 + flat) / flat;
                for h in &hit {
                    for m in &miss {
                        assert!((h / m / ratio - 1.0).abs() < 1e-3, "{map}: a shot that hits has {h}, one that never does {m}, and should have {ratio} times as much");
                    }
                }
            }
        }
        println!("{map}: {seen} steps with shots that hit and shots that don't");
        assert!(seen > 40, "{map}: only {seen}");
    }
}
