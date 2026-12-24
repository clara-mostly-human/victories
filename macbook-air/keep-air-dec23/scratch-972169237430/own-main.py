p = "/Users/me/Projects/victris/accel/netbench/src/main.rs"; s = open(p).read()
a = "use std::hint::black_box;\n"; assert s.count(a) == 1; s = s.replace(a, "mod own;\n" + a)
b = '        "spread" => {\n'; assert s.count(b) == 1
new = '''        "own-old" => {
            // own-old MAP OLD.az OUT.az GAMES: for tests, AZG2 games with each side's belief worked out from what it saw (own::from_old)
            let (mut o, mut ts) = (Vec::new(), Vec::new());
            for g in GameLog::read_all(&std::fs::read(&a[2]).unwrap()).iter().take(a[4].parse().unwrap()) { own::from_old(&e, g, &mut ts).write(&mut o); }
            std::fs::write(&a[3], o).unwrap();
        }
        "own-check" => {
            // own-check MAP FILES...: does anything hidden reach the inputs (own::check)
            let g: Vec<own::Game> = a[2..].iter().flat_map(|f| own::Game::read_all(&std::fs::read(f).unwrap())).collect();
            own::check(&e, &g);
        }
        "own-spread" => {
            // own-spread MAP OUTDIR CHUNKS EPOCHS FILES...: as spread, for lessons in which each side is taught on what it believed (AZG3).
            // One game in 64 is held out (test.bin); ALL=FILE: every game, with a line a game in FILE (positions, result). MIX as in spread.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let mix = std::env::var("MIX").ok().map_or(0.5, |v| v.parse::<f32>().unwrap());
            let all = std::env::var("ALL").ok();
            use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
            let [next, kept, held, games, lost, taught, hidden] = [(); 7].map(|_| AtomicUsize::new(0));
            let (files, list) = (&a[5..], std::sync::Mutex::new(String::new()));
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let mut x = Inputs::default();
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let (mut buf, mut tbuf) = (vec![vec![Vec::new(); chunks]; epochs], Vec::new());
                for (gi, g) in own::Game::read_all(&std::fs::read(f).unwrap()).iter().enumerate() {
                    let Some(ls) = own::lessons(&e, g, mix) else { lost.fetch_add(1, Relaxed); continue };
                    games.fetch_add(1, Relaxed);
                    for (_, i, l) in &ls { for x in 0..2 { if l.pol[x].iter().any(|v| *v > 0) { taught.fetch_add(1, Relaxed); hidden.fetch_add((g.ticks[*i].side[x].unwrap().age > 0) as usize, Relaxed); } } }
                    if all.is_some() { list.lock().unwrap().push_str(&format!("{} {}\\n", ls.len(), g.z)); }
                    if gi % 64 == 0 || all.is_some() { for (_, _, l) in &ls { l.lay(&e, PAD, &mut x, &mut tbuf); } held.fetch_add(ls.len(), Relaxed); continue }
                    kept.fetch_add(ls.len(), Relaxed);
                    for (_, _, l) in &ls {
                        let base = rng.below(imgs.len());
                        for ep in 0..epochs {
                            let (k, c) = (imgs[(base + ep) % imgs.len()], rng.below(chunks));
                            if k == 0 { l.lay(&e, PAD, &mut x, &mut buf[ep][c]) } else { l.image(&sym, k).lay(&e, PAD, &mut x, &mut buf[ep][c]) }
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
            println!("{} games ({} did not replay), {} positions, {} held out, {} files; shares taught for {} sides, {} of them with the opponent out of sight", games.load(Relaxed), lost.load(Relaxed), kept.load(Relaxed), held.load(Relaxed), files.len(), taught.load(Relaxed), hidden.load(Relaxed));
        }
'''
s = s.replace(b, new + b); open(p, "w").write(s)
