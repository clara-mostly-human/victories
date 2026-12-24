# adds (bench.py on) or removes (off) the in-place timing of a missed last tick; never committed
import sys,re
p='/Users/me/Projects/victris/air-gpu/field-marshal/crates/bot/src/bin/grow3.rs'
s=open(p).read()
s=re.sub(r'//BENCH<.*?//BENCH>\n','',s,flags=re.S)
if sys.argv[1]=='on':
    a="    c.n.ones_new += 1;\n"
    assert s.count(a)==1
    s=s.replace(a,a+'''//BENCH<
    if c.n.ones_new % 64 == 0 {
        const N: u32 = 40;
        let (mut o, mut t) = (Vec::with_capacity(256), Vec::with_capacity(256));
        let mut lap = |i: usize, f: &mut dyn FnMut()| {
            f();
            let t0 = Instant::now();
            for _ in 0..N { f(); }
            BENCH[i].fetch_add(t0.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        };
        lap(0, &mut || { turns(c.e, s, c.x, 1, &mut o); turns(c.e, s, 1 - c.x, 1, &mut t); });
        lap(1, &mut || { turns(c.e, s, c.x, 1, &mut o); turns(c.e, s, 1 - c.x, 1, &mut t); std::hint::black_box(l.rules.play(s, c.x, &mut o, &mut t)); });
        turns(c.e, s, c.x, 1, &mut o); turns(c.e, s, 1 - c.x, 1, &mut t);
        let g = l.rules.play(s, c.x, &mut o, &mut t);
        lap(2, &mut || { std::hint::black_box(g.bounds()); });
        lap(3, &mut || { let (a, b) = g.bounds(); if a != b { let (m, r, k) = distinct(&g.gains(), o.len(), t.len()); std::hint::black_box(lp_game(&m, r.len(), k.len())); } });
        lap(4, &mut || { std::hint::black_box(c.win.key(s, c.x, 1)); });
        lap(5, &mut || { std::hint::black_box(step(&mut *c, s, RawTurn::IDLE, RawTurn::IDLE)); });
        BENCH[7].fetch_add(N as u64, std::sync::atomic::Ordering::Relaxed);
    }
//BENCH>
''')
    a="/// --one-check 1: every one-tick table"
    s=s.replace(a,'''//BENCH<
static BENCH: [std::sync::atomic::AtomicU64; 8] = [const { std::sync::atomic::AtomicU64::new(0) }; 8];
//BENCH>
'''+a,1)
    a='    eprintln!("games solved by the simplex'
    assert s.count(a)==1
    s=s.replace(a,'''//BENCH<
    let b: Vec<f64> = BENCH.iter().map(|k| k.load(std::sync::atomic::Ordering::Relaxed) as f64).collect();
    eprintln!("BENCH ns: turns {:.0}, play {:.0}, bounds {:.0}, open games {:.0}, key {:.0}, idle step {:.0} (n {})", b[0] / b[7], (b[1] - b[0]) / b[7], b[2] / b[7], (b[3] - b[2]) / b[7], b[4] / b[7], b[5] / b[7], b[7]);
//BENCH>
'''+a)
open(p,'w').write(s)
