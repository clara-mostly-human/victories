import re
p='netbench/src/main.rs'; s=open(p).read()
if '"spread"' not in s:
    s=s.replace('''        "dump" => {''','''        "spread" => {
            // spread MAP OUTDIR CHUNKS EPOCHS FILES...: many files' positions spread at random over CHUNKS
            // files an epoch, each position in another image each epoch; one game in 64 is held out
            // (OUTDIR/test.bin). A record: 2 x (PAD u16 idx, PAD f16 val), 2 x 68 legal, 2 x 68 shares, target f32.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let (next, most, kept, held) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
            use std::sync::atomic::Ordering::Relaxed;
            let files = &a[5..];
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let (mut x, mut ts) = (Inputs::default(), Vec::new());
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let mut buf: Vec<Vec<Vec<u8>>> = vec![vec![Vec::new(); chunks]; epochs];
                let mut tbuf = Vec::new();
                let mut lay = |r: &Sample, o: &mut Vec<u8>| {
                    for f in 0..2 {
                        encode(&e, &r.s, f, &mut x);
                        most.fetch_max(x.n, Relaxed);
                        assert!(x.n <= PAD, "{} inputs", x.n);
                        for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                        for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                    }
                    for f in 0..2 {
                        let mut legal = [0u8; CLASSES];
                        turns(&e, &r.s, f, &mut ts);
                        for t in &ts { legal[class_of(t)] = 1; }
                        o.extend_from_slice(&legal);
                    }
                    for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                    o.extend_from_slice(&value_target(r, 0.5).to_le_bytes());
                };
                for (gi, g) in GameLog::read_all(&std::fs::read(f).unwrap()).iter().enumerate() {
                    let mut v = Vec::new();
                    assert!(g.samples(&e, &mut v), "a game did not replay");
                    if gi % 64 == 0 { for r in &v { lay(r, &mut tbuf); } held.fetch_add(v.len(), Relaxed); continue; }
                    kept.fetch_add(v.len(), Relaxed);
                    for r in &v {
                        let base = rng.below(imgs.len());
                        for ep in 0..epochs {
                            let k = imgs[(base + ep) % imgs.len()];
                            let c = rng.below(chunks);
                            if k == 0 { lay(r, &mut buf[ep][c]) } else { lay(&sym.image(k, r), &mut buf[ep][c]) }
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            println!("{} positions, {} held out, {} images, at most {} inputs a view, {} files", kept.load(Relaxed), held.load(Relaxed), imgs.len(), most.load(Relaxed), files.len());
        }
        "dump" => {''',1)
    s=s.replace('''fn main() {''','''/// f32 to the bits of a half float (values here are small and never denormal but for zero)
fn half(v: f32) -> u16 {
    if v == 0.0 { return 0; }
    let b = v.to_bits();
    let (sign, exp, man) = ((b >> 16) & 0x8000, ((b >> 23) & 0xff) as i32 - 127 + 15, b & 0x7f_ffff);
    if exp <= 0 { return sign as u16; }
    if exp >= 31 { return (sign | 0x7c00) as u16; }
    let r = (sign | (exp as u32) << 10 | man >> 13) + ((man >> 12) & 1);
    r as u16
}

fn main() {''',1)
    open(p,'w').write(s)
