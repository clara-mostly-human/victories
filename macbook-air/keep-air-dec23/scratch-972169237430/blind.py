p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
s = s.replace("mod own;\n", "mod own;\n#[allow(dead_code)]\nmod ownlog;\n", 1)
b = '        "own-old" => {\n'; assert s.count(b) == 1
new = '''        "blind-check" => {
            // blind-check MAP FILES...: lessons of the isolation self-play (ownlog.rs: one side of one tick, the position as it believed it). The truth about a
            // fighter is in its OWN record of the same tick, so what the other side believed of it can be compared: a belief about hidden things that is
            // always right was copied from the truth. By ticks since last seen; also shots, pads, sight and the list of turns.
            use victris_engine::observe::can_see;
            use victris_engine::state::*;
            let g: Vec<ownlog::Game> = a[2..].iter().flat_map(|f| ownlog::Game::read_all(&std::fs::read(f).unwrap())).collect();
            let recs: usize = g.iter().map(|q| q.recs.len()).sum();
            let kinds: Vec<usize> = (0..4).map(|k| g.iter().flat_map(|q| &q.recs).filter(|r| r.kind == k).count()).collect();
            println!("{} games on {:?}, {recs} records: {} decided in sight, {} out of sight, {} from the store, {} without a turn; fighter 0 won {}, drew {}, lost {}; {:.0} ticks a game", g.len(), g.first().map(|q| q.map.clone()), kinds[1], kinds[2], kinds[3], kinds[0],
                g.iter().filter(|q| q.z > 0).count(), g.iter().filter(|q| q.z == 0).count(), g.iter().filter(|q| q.z < 0).count(), g.iter().map(|q| q.recs.last().map_or(0, |r| r.tick + 1) as f64).sum::<f64>() / g.len().max(1) as f64);
            assert!(g.iter().all(|q| q.map == a[1]), "another map's games");
            // [right, of] for tile, hp, step, dash, first attack's cooldown, state; by bin: in sight, hidden 1 to 2, 3 to 5, 6 to 15, 16 and more, never seen
            let mut t = [[[0usize; 2]; 7]; 6];
            let (mut pads, mut shots, mut blasts, mut own, mut off, mut sight, mut single, mut ghost) = ([[0usize; 2]; 2], [[0usize; 2]; 2], [[0usize; 2]; 2], [0usize; 2], [0usize; 2], [0usize; 2], 0usize, 0usize);
            let mut ts = Vec::new();
            for q in &g {
                let mut by: std::collections::HashMap<(i32, u8), &ownlog::Rec> = Default::default();
                for r in &q.recs { if by.insert((r.tick, r.me), r).is_some() { println!("two records of one side at tick {}", r.tick); } }
                for r in &q.recs {
                    let (x, y) = (r.me as usize, 1 - r.me as usize);
                    // every share must be on offer
                    for c in 0..CLASSES { if r.pol[c] > 0 { off[1] += 1; off[0] += r.offer[c] as usize; } }
                    turns_full(&e, &r.s, x, &[None; 3], 2, &mut ts);
                    let Some(o) = by.get(&(r.tick, 1 - r.me)) else { single += 1; continue };
                    let (me, tr) = (&r.s.fighters[x], &o.s.fighters[y]);
                    let b = &r.s.fighters[y];
                    let sees = can_see(&e.rules, &e.map, me.pos, tr.pos);
                    let age = r.last_seen.map(|(k, _)| r.tick - k);
                    sight[1] += 1; sight[0] += (sees == (age == Some(0))) as usize;
                    let w = if sees { 0 } else { match age { None => 5, Some(k) if k <= 2 => 1, Some(k) if k <= 5 => 2, Some(k) if k <= 15 => 3, _ => 4 } };
                    let last = r.last_seen.map_or(false, |(_, p)| p == tr.pos);
                    for (i, ok) in [b.pos == tr.pos, last, b.hp == tr.hp, b.cd_move == tr.cd_move, b.cd_dash == tr.cd_dash, b.cd_attack == tr.cd_attack, b.state == tr.state].into_iter().enumerate() { t[w][i][1] += 1; t[w][i][0] += ok as usize; }
                    // the other's shots and blasts, from its own record: known here when in sight, and when not
                    for p in o.s.projectiles().iter().filter(|p| p.owner as usize == y) { let v = can_see(&e.rules, &e.map, me.pos, p.pos) as usize; shots[v][1] += 1; shots[v][0] += r.s.projectiles().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.exact_pos == p.exact_pos) as usize; }
                    for p in o.s.areas().iter().filter(|p| p.owner as usize == y) { let v = can_see(&e.rules, &e.map, me.pos, p.pos) as usize; blasts[v][1] += 1; blasts[v][0] += r.s.areas().iter().any(|k| k.owner == p.owner && k.pos == p.pos && k.explodes_tick == p.explodes_tick) as usize; }
                    // a shot of the other's believed that the other has not fired
                    ghost += r.s.projectiles().iter().filter(|k| k.owner as usize == y && !o.s.projectiles().iter().any(|p| p.owner == k.owner && p.pos == k.pos)).count();
                    // the other must not know better than I do what I have on my own side
                    own[1] += 1; own[0] += (r.s.tick == o.s.tick && r.s.zone_radius == o.s.zone_radius) as usize;
                    // pads: one that I do not see and the other does tells the truth
                    for (k, d) in e.map.pads.iter().enumerate() {
                        let (a1, a2) = (can_see(&e.rules, &e.map, me.pos, d.pos), can_see(&e.rules, &e.map, tr.pos, d.pos));
                        if a2 { let v = a1 as usize; let left = |p: &Pad| if p.available { 0 } else { p.respawn_tick }; pads[v][1] += 1; pads[v][0] += (left(&r.s.pads[k]) == left(&o.s.pads[k])) as usize; }
                    }
                }
            }
            let pc = |q: [usize; 2]| if q[1] == 0 { "     -".into() } else { format!("{:5.1}%", 100.0 * q[0] as f64 / q[1] as f64) };
            println!("what a side believed of the opponent and is right:   records   tile  last-seen tile   hp   step cd  dash cd  attack cds  state");
            for (w, n) in ["in sight", "hidden 1 to 2 ticks", "hidden 3 to 5", "hidden 6 to 15", "hidden 16 and more", "never seen yet"].iter().enumerate() { println!("  {n:22} {:9}  {}  {}  {}  {}  {}  {}  {}", t[w][0][1], pc(t[w][0]), pc(t[w][1]), pc(t[w][2]), pc(t[w][3]), pc(t[w][4]), pc(t[w][5]), pc(t[w][6])); }
            println!("the opponent's shots known: in sight {} of {}, out of sight {} of {}; blasts: {} of {}, {} of {}; shots believed that were never fired: {ghost}", pc(shots[1]), shots[1][1], pc(shots[0]), shots[0][1], pc(blasts[1]), blasts[1][1], pc(blasts[0]), blasts[0][1]);
            println!("pads as the opponent sees them: when I see them too {} of {}, when I do not {} of {}", pc(pads[1]), pads[1][1], pc(pads[0]), pads[0][1]);
            println!("tick and zone the same on both sides {}; sight as the true tiles say {}; shares on kinds that were on offer {}; records without the other side's: {single}", pc(own), pc(sight), pc(off));
        }
        "blind-spread" => {
            // blind-spread MAP OUTDIR CHUNKS EPOCHS FILES...: as spread, for the isolation self-play's lessons (ownlog.rs). A record teaches the shares of its one side;
            // the other side has none. HOLD=N: one game in N is held out (64). ALL=FILE, MIX as in spread.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let mix = std::env::var("MIX").ok().map_or(0.5, |v| v.parse::<f32>().unwrap());
            let hold: u64 = std::env::var("HOLD").ok().map_or(64, |v| v.parse().unwrap());
            let all = std::env::var("ALL").ok();
            use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
            let [next, kept, held, games, taught, hidden, long] = [(); 7].map(|_| AtomicUsize::new(0));
            let (files, list) = (&a[5..], std::sync::Mutex::new(String::new()));
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let mut x = Inputs::default();
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let (mut buf, mut tbuf) = (vec![vec![Vec::new(); chunks]; epochs], Vec::new());
                let mut lay = |r: &Sample, me: usize, offer: &[bool; CLASSES], o: &mut Vec<u8>| {
                    for f in 0..2 {
                        encode(&e, &r.s, f, &mut x);
                        if x.n > PAD { long.fetch_add(1, Relaxed); x.n = PAD; }
                        for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                        for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                    }
                    for f in 0..2 { for c in 0..CLASSES { o.push((f == me && (offer[c] || r.pol[f][c] > 0)) as u8); } }
                    for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                    o.extend_from_slice(&value_target(r, mix).to_le_bytes());
                };
                for g in ownlog::Game::read_all(&std::fs::read(f).unwrap()) {
                    assert!(g.map == a[1], "a game on {}", g.map);
                    games.fetch_add(1, Relaxed);
                    for r in &g.recs { if r.pol.iter().any(|v| *v > 0) { taught.fetch_add(1, Relaxed); hidden.fetch_add((r.kind == ownlog::UNSEEN) as usize, Relaxed); } }
                    if all.is_some() { list.lock().unwrap().push_str(&format!("{} {}\\n", g.recs.len(), g.z)); }
                    if g.id % hold == 0 || all.is_some() { for r in &g.recs { lay(&r.sample(g.z), r.me as usize, &r.offer, &mut tbuf); } held.fetch_add(g.recs.len(), Relaxed); continue }
                    kept.fetch_add(g.recs.len(), Relaxed);
                    for r in &g.recs {
                        let (l, base) = (r.sample(g.z), rng.below(imgs.len()));
                        for ep in 0..epochs {
                            let (k, c) = (imgs[(base + ep) % imgs.len()], rng.below(chunks));
                            if k == 0 { lay(&l, r.me as usize, &r.offer, &mut buf[ep][c]); continue }
                            let mut offer = [false; CLASSES];
                            for c in 0..CLASSES { offer[sym.class(k, c)] = r.offer[c]; }
                            lay(&sym.image(k, &l), r.me as usize, &offer, &mut buf[ep][c]);
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            if let Some(f) = &all { std::fs::write(f, list.lock().unwrap().as_str()).unwrap(); }
            println!("{} games, {} records taught, {} held out, {} files, {} views cut; shares in {}, {} of them decided out of sight", games.load(Relaxed), kept.load(Relaxed), held.load(Relaxed), files.len(), long.load(Relaxed), taught.load(Relaxed), hidden.load(Relaxed));
        }
'''
s = s.replace(b, new + b); open(p, "w").write(s)
