//! owntrain: teaches the network from lessons of self-play in isolation (`ownlog`, written by `ownplay`).
//!
//!   owntrain --map M --out NET.json --data FILE.own ... [--init NET.json] [--h1 512] [--h2 256] [--epochs 3] [--lr 0.001]
//!            [--batch 256] [--lambda 0.5] [--pw 1] [--eps 0.0001] [--threads 4] [--holdout 0.05] [--seed 1] [--check]
//!
//! `--ahead N`: in place of the search's value at that very turn, the lesson says what the same side's searches found from there on: each turn's
//! value counts exp(-1/N) of the one before it, and the result what is left at the end (N 20: mostly the next 20 to 40 turns). Less luck in it
//! than in the result, and more to learn than from the search of the turn itself. How much of it: --lambda, 1 = nothing else.
//! `--surprise S`: a share S of the pass goes to lessons by how far the search's shares are from what the network would have said before the
//! pass (0.5: half to all alike, half by that), so a turn it has long learned comes up less often and one where the search found something more often.
//!
//! `--versus FROZEN.json`: lessons of an attacker (`ownplay`, ROOT/attack.txt), one side only. The chance to win is worked out as its search does
//! (`Search::attack`): the attacker's view by the network being taught, the other's by FROZEN, which stays as it is.
//!
//! What it teaches is `pvnet::loss_grad`'s, position for position (--check compares the two); it is made for speed: each thread
//! takes its part of a batch through the layers together, so a layer's weights are read once for 16 positions, not once for each.

use std::sync::Barrier;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::{act, act_d, class_of, encode, loss_grad, turns, value_target, Inputs, PvNet, Sample, Scratch, Sym, CLASSES, IN};
use victris_engine::pvsearch::Rng;
use victris_engine::{Engine, RawTurn};

/// The turns the mixed final move drew, with their odds by kind of turn out of 255: from `drawn-at TICK.SIDE:KIND=ODDS,..;..` in the lines about the games.
fn drawn_odds(t: &str) -> std::collections::HashMap<(u64, i32, u8), [f32; CLASSES]> {
    let mut out = std::collections::HashMap::new();
    for l in t.lines() {
        let Some((_, rest)) = l.split_once(" drawn-at ") else { continue };
        let id: u64 = l.split(' ').next().unwrap().parse().unwrap();
        for d in rest.split(' ').next().unwrap().split(';') {
            let (at, odds) = d.split_once(':').expect("drawn-at");
            let (tick, side) = at.split_once('.').expect("drawn-at");
            let mut o = [0f32; CLASSES];
            odds.split(',').for_each(|w| { let (c, v) = w.split_once('=').expect("drawn-at"); o[c.parse::<usize>().unwrap()] = v.parse().unwrap() });
            out.insert((id, tick.parse().unwrap(), side.parse().unwrap()), o);
        }
    }
    out
}
fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// c += x[0] * b[0] + ... + x[7] * b[7], all of c's length.
#[inline(always)]
fn fold8(c: &mut [f32], x: &[f32; 8], b: [&[f32]; 8]) {
    let n = c.len();
    assert!(b.iter().all(|r| r.len() >= n));
    let mut j = 0;
    #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
    unsafe {
        use std::arch::x86_64::*;
        let v = x.map(|x| _mm512_set1_ps(x));
        while j + 32 <= n {
            let (mut p, mut q) = (_mm512_loadu_ps(c.as_ptr().add(j)), _mm512_loadu_ps(c.as_ptr().add(j + 16)));
            for k in 0..8 {
                p = _mm512_fmadd_ps(v[k], _mm512_loadu_ps(b[k].as_ptr().add(j)), p);
                q = _mm512_fmadd_ps(v[k], _mm512_loadu_ps(b[k].as_ptr().add(j + 16)), q);
            }
            _mm512_storeu_ps(c.as_mut_ptr().add(j), p);
            _mm512_storeu_ps(c.as_mut_ptr().add(j + 16), q);
            j += 32;
        }
    }
    while j < n {
        let mut s = c[j];
        for k in 0..8 {
            s += x[k] * b[k][j];
        }
        c[j] = s;
        j += 1;
    }
}

/// C += A x B, by rows: C m x n, A m x k (`a(i, k)`), B k x n; k in blocks of 8, zero rows for what is left.
#[inline(always)]
fn mul(c: &mut [f32], n: usize, k: usize, a: impl Fn(usize, usize) -> f32, b: &[f32]) {
    let zero = [0.0f32; 1024];
    // 32 rows of B at a time stay near while all of C passes over them
    let mut from = 0;
    while from < k {
        let to = (from + 32).min(k);
        for (i, c) in c.chunks_exact_mut(n).enumerate() {
            let mut at = from;
            while at < to {
                let x = std::array::from_fn(|r| if at + r < k { a(i, at + r) } else { 0.0 });
                let rows = std::array::from_fn(|r| if at + r < k { &b[(at + r) * n..(at + r + 1) * n] } else { &zero[..n] });
                fold8(c, &x, rows);
                at += 8;
            }
        }
        from = to;
    }
}

#[derive(Default, Clone, Copy)]
struct Sum {
    n: f64,
    value: f64,
    decided: f64,
    hit: f64,
    policy: f64,
    floor: f64,
    pn: f64,
    top: f64,
}

impl Sum {
    fn merge(&mut self, o: &Sum) {
        for (a, b) in [(&mut self.n, o.n), (&mut self.value, o.value), (&mut self.decided, o.decided), (&mut self.hit, o.hit), (&mut self.policy, o.policy), (&mut self.floor, o.floor), (&mut self.pn, o.pn), (&mut self.top, o.top)] {
            *a += b;
        }
    }
    fn line(&self) -> String {
        format!(
            "value loss {:.4}, picks the winner {:.1}%; moves loss {:.4} (the search's own spread {:.4}), same first choice as the search {:.1}%",
            self.value / self.n.max(1.0), 100.0 * self.hit / self.decided.max(1.0), self.policy / self.pn.max(1.0), self.floor / self.pn.max(1.0), 100.0 * self.top / self.pn.max(1.0)
        )
    }
}

/// One thread's working room.
#[derive(Default)]
struct Room {
    x: Vec<Inputs>,
    z1: Vec<f32>,
    a1: Vec<f32>,
    z2: Vec<f32>,
    a2: Vec<f32>,
    out: Vec<f32>,
    dl: Vec<f32>,
    dg: Vec<f32>,
    dz2: Vec<f32>,
    dz1: Vec<f32>,
    t2t: Vec<f32>,
    turns: Vec<RawTurn>,
}

/// `loss_grad` of all of `rs`, summed; with `grad` its slopes are added there.
fn many(net: &PvNet, e: &Engine, rs: &[(Sample, f32)], lambda: f32, pw: f32, m: &mut Room, grad: Option<&mut [f32]>) -> Sum {
    let (h1, h2, l, w) = (net.h1, net.h2, net.layout(), &net.w[..]);
    let rows = 2 * rs.len();
    m.x.resize(rows, Inputs::default());
    let fill = |v: &mut Vec<f32>, n: usize| {
        v.clear();
        v.resize(n, 0.0);
    };
    for (i, (r, _)) in rs.iter().enumerate() {
        encode(e, &r.s, 0, &mut m.x[2 * i]);
        encode(e, &r.s, 1, &mut m.x[2 * i + 1]);
    }
    // forward
    m.z1.clear();
    for x in &m.x {
        let at = m.z1.len();
        m.z1.extend_from_slice(&w[l.b1..l.b1 + h1]);
        let zero = &w[..h1];
        let mut k = 0;
        while k < x.n {
            let v = std::array::from_fn(|r| if k + r < x.n { x.val[k + r] } else { 0.0 });
            let b = std::array::from_fn(|r| if k + r < x.n { &w[l.t1 + x.idx[k + r] as usize * h1..][..h1] } else { zero });
            fold8(&mut m.z1[at..], &v, b);
            k += 8;
        }
    }
    m.a1.clear();
    m.a1.extend(m.z1.iter().map(|z| act(*z)));
    m.z2.clear();
    (0..rows).for_each(|_| m.z2.extend_from_slice(&w[l.b2..l.b2 + h2]));
    let a1 = &m.a1;
    mul(&mut m.z2, h2, h1, |i, k| a1[i * h1 + k], &w[l.t2..l.t2 + h1 * h2]);
    m.a2.clear();
    m.a2.extend(m.z2.iter().map(|z| act(*z)));
    m.out.clear();
    (0..rows).for_each(|_| m.out.extend_from_slice(&w[l.pb..l.pb + CLASSES]));
    let a2 = &m.a2;
    mul(&mut m.out, CLASSES, h2, |i, k| a2[i * h2 + k], &w[l.tp..l.tp + h2 * CLASSES]);
    // losses
    let mut sum = Sum::default();
    fill(&mut m.dl, rows * CLASSES);
    fill(&mut m.dg, rows);
    let eps = 1e-7f32;
    for (i, (r, other)) in rs.iter().enumerate() {
        let g = |f: usize| if !other.is_nan() && r.s.since.who as usize != f { *other } else { w[l.vb] + m.a2[(2 * i + f) * h2..][..h2].iter().zip(&w[l.vw..l.vw + h2]).map(|(a, b)| a * b).sum::<f32>() };
        let d = g(0) - g(1);
        let p = 1.0 / (1.0 + (-d).exp());
        let t = value_target(r, lambda);
        sum.n += 1.0;
        sum.value -= (t * (p + eps).ln() + (1.0 - t) * (1.0 - p + eps).ln()) as f64;
        sum.decided += (r.z != 0) as u8 as f64;
        sum.hit += (r.z != 0 && (d > 0.0) == (r.z > 0)) as u8 as f64;
        (m.dg[2 * i], m.dg[2 * i + 1]) = (p - t, t - p);
        if !other.is_nan() {
            m.dg[2 * i + 1 - r.s.since.who as usize] = 0.0;
        }
        for f in 0..2 {
            let total: u32 = r.pol[f].iter().map(|v| *v as u32).sum();
            if total == 0 {
                continue;
            }
            let mut legal: [bool; CLASSES] = std::array::from_fn(|c| r.pol[f][c] > 0);
            turns(e, &r.s, f, &mut m.turns);
            m.turns.iter().for_each(|t| legal[class_of(t)] = true);
            if legal.iter().filter(|l| **l).count() < 2 {
                continue;
            }
            let logits = &m.out[(2 * i + f) * CLASSES..][..CLASSES];
            let top = (0..CLASSES).filter(|c| legal[*c]).map(|c| logits[c]).fold(f32::MIN, f32::max);
            let sm: [f32; CLASSES] = std::array::from_fn(|c| if legal[c] { (logits[c] - top).exp() } else { 0.0 });
            let all: f32 = sm.iter().sum();
            let (mut best_net, mut best_pi) = ((f32::MIN, 0), (0u8, 0));
            for c in (0..CLASSES).filter(|c| legal[*c]) {
                let (q, pi) = (sm[c] / all, r.pol[f][c] as f32 / total as f32);
                if pi > 0.0 {
                    sum.policy -= (pi * (q + eps).ln()) as f64;
                    sum.floor -= (pi * pi.ln()) as f64;
                }
                m.dl[(2 * i + f) * CLASSES + c] = pw * (q - pi);
                if logits[c] > best_net.0 {
                    best_net = (logits[c], c);
                }
                if r.pol[f][c] > best_pi.0 {
                    best_pi = (r.pol[f][c], c);
                }
            }
            sum.pn += 1.0;
            sum.top += (best_net.1 == best_pi.1) as u8 as f64;
        }
    }
    let Some(grad) = grad else { return sum };
    // backward
    fill(&mut m.dz2, rows * h2);
    {
        // dl x tp', with tp' laid out by kind of turn
        let mut tpt = vec![0.0f32; CLASSES * h2];
        for j in 0..h2 {
            for c in 0..CLASSES {
                tpt[c * h2 + j] = w[l.tp + j * CLASSES + c];
            }
        }
        let dl = &m.dl;
        mul(&mut m.dz2, h2, CLASSES, |i, k| dl[i * CLASSES + k], &tpt);
    }
    for i in 0..rows {
        let dg = m.dg[i];
        grad[l.vb] += dg;
        for j in 0..h2 {
            let at = i * h2 + j;
            grad[l.vw + j] += dg * m.a2[at];
            m.dz2[at] = (m.dz2[at] + dg * w[l.vw + j]) * act_d(m.z2[at]);
            grad[l.b2 + j] += m.dz2[at];
        }
        for c in 0..CLASSES {
            grad[l.pb + c] += m.dl[i * CLASSES + c];
        }
    }
    let a2 = &m.a2;
    mul(&mut grad[l.tp..l.tp + h2 * CLASSES], CLASSES, rows, |j, i| a2[i * h2 + j], &m.dl);
    let a1 = &m.a1;
    mul(&mut grad[l.t2..l.t2 + h1 * h2], h2, rows, |j, i| a1[i * h1 + j], &m.dz2);
    m.t2t.resize(h1 * h2, 0.0);
    for ib in (0..h1).step_by(16) {
        for j in 0..h2 {
            for i in ib..(ib + 16).min(h1) {
                m.t2t[j * h1 + i] = w[l.t2 + i * h2 + j];
            }
        }
    }
    fill(&mut m.dz1, rows * h1);
    let dz2 = &m.dz2;
    mul(&mut m.dz1, h1, h2, |i, k| dz2[i * h2 + k], &m.t2t);
    for (i, x) in m.x.iter().enumerate() {
        let d = &mut m.dz1[i * h1..(i + 1) * h1];
        for (d, z) in d.iter_mut().zip(&m.z1[i * h1..(i + 1) * h1]) {
            *d *= act_d(*z);
        }
        grad[l.b1..l.b1 + h1].iter_mut().zip(d.iter()).for_each(|(g, d)| *g += *d);
        for k in 0..x.n {
            let v = x.val[k];
            grad[l.t1 + x.idx[k] as usize * h1..][..h1].iter_mut().zip(d.iter()).for_each(|(g, d)| *g += v * *d);
        }
    }
    sum
}

/// Numbers several threads write to in turns the barriers keep apart.
struct Shared<T>(*mut T);
unsafe impl<T> Sync for Shared<T> {}
unsafe impl<T> Send for Shared<T> {}
impl<T> Shared<T> {
    #[allow(clippy::mut_from_ref)]
    unsafe fn get(&self) -> &mut T {
        &mut *self.0
    }
}

/// Every turn's value becomes the mean of its side's own from there on, each counting `keep` of the one before, with the result at the end.
fn look_ahead(g: &mut Game, keep: f32) {
    let mut later = [g.z as f32; 2];
    for r in g.recs.iter_mut().rev() {
        let l = &mut later[r.me as usize];
        if let Some(q) = r.q {
            *l = (1.0 - keep) * q + keep * *l;
        }
        r.q = Some(*l);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (map, out, init): (String, String, String) = (arg(&args, "--map", "columns-21".into()), arg(&args, "--out", "net.json".into()), arg(&args, "--init", String::new()));
    let (h1, h2): (usize, usize) = (arg(&args, "--h1", 512), arg(&args, "--h2", 256));
    let (epochs, batch, threads): (usize, usize, usize) = (arg(&args, "--epochs", 3), arg(&args, "--batch", 256), arg(&args, "--threads", 4));
    let (lr0, lambda, pw, eps): (f32, f32, f32, f32) = (arg(&args, "--lr", 0.001), arg(&args, "--lambda", 0.5), arg(&args, "--pw", 1.0), arg(&args, "--eps", 1e-4));
    let ahead: f32 = arg(&args, "--ahead", 0.0);
    let surprise: f64 = arg(&args, "--surprise", 0.0);
    let (holdout, seed): (f64, u64) = (arg(&args, "--holdout", 0.05), arg(&args, "--seed", 1));
    let files: Vec<&String> = args.iter().position(|a| a == "--data").map(|i| args[i + 1..].iter().take_while(|a| !a.starts_with("--")).collect()).unwrap_or_default();
    let e = Engine::shipped(&map);
    let sym = Sym::of(&e);
    let images: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
    let mut rng = Rng::new(seed);
    let (mut train, mut held): (Vec<(Sample, f32)>, Vec<(Sample, f32)>) = (Vec::new(), Vec::new());
    let mut games = 0;
    let mut net = if init.is_empty() { PvNet::blank(&map, h1, h2, seed) } else { PvNet::load(std::path::Path::new(&init)).expect("cannot read --init").widened() };
    net.one_ages();
    assert!(net.n_in == IN && net.h1 <= 1024 && net.h2 <= 1024);
    // `--mix-odds F`: where the mixed final move drew the turn, the lesson in moves is that draw's odds (a share F of it, the rest the search's own shares): `drawn-at` in the games' lines
    let mix_odds: f32 = arg(&args, "--mix-odds", 0.0);
    let mut drawn_turns = 0;
    let rival_side = args.iter().any(|a| a == "--rival-side");
    let mut left_out = 0;
    for f in &files {
        let drawn = if mix_odds > 0.0 { drawn_odds(&std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default()) } else { Default::default() };
        for mut g in Game::read_all(&std::fs::read(f).unwrap_or_else(|_| panic!("cannot read {f}"))) {
            assert!(g.map == map, "{f} is from {}", g.map);
            games += 1;
            for r in g.recs.iter_mut().filter(|r| r.kind == victris_engine::ownlog::SEEN) {
                let Some(o) = drawn.get(&(g.id, r.tick, r.me)) else { continue };
                let all: f32 = r.pol.iter().map(|v| *v as f32).sum();
                if all <= 0.0 { continue }
                r.pol = std::array::from_fn(|c| ((1.0 - mix_odds) * 255.0 * r.pol[c] as f32 / all + mix_odds * o[c]).round() as u8);
                drawn_turns += 1;
            }
            // whole games are held out, the same ones whichever generation asks
            let mut h = Rng::new(g.id ^ 0x5bd1);
            let to = if h.unit() < holdout { &mut held } else { &mut train };
            g.with_since(&e);
            // a side that never says what its search made of a turn is an attacker (`ownplay`, rivals.txt) or another bot: it plays by other rules on purpose, and all it
            // would teach is who won, the same for each of its turns. Only our own side is a lesson (`--rival-side`: both, as until Dec 24)
            if !rival_side {
                let ours = [0, 1].map(|i| g.recs.iter().any(|r| r.me == i && r.q.is_some()));
                let before = g.recs.len();
                g.recs.retain(|r| ours[r.me as usize]);
                left_out += before - g.recs.len();
            }
            if ahead > 0.0 {
                look_ahead(&mut g, (-1.0 / ahead).exp());
            }
            to.extend(g.recs.iter().filter(|r| r.kind != victris_engine::ownlog::BEFORE).map(|r| (r.sample(g.z), f32::NAN)));
        }
    }
    assert!(!train.is_empty(), "no positions to learn from");
    if left_out > 0 { println!("{left_out} turns of attackers are no lesson") }
    if mix_odds > 0.0 { println!("the mix's odds are the lesson in {drawn_turns} turns") }
    let versus: String = arg(&args, "--versus", String::new());
    if !versus.is_empty() {
        let mut f = PvNet::load(std::path::Path::new(&versus)).expect("cannot read --versus").widened();
        f.one_ages();
        let part = |l: &mut [(Sample, f32)]| std::thread::scope(|sc| {
            for l in l.chunks_mut(l.len().div_ceil(threads).max(1)) {
                let (f, e) = (&f, &e);
                sc.spawn(move || {
                    let (mut x, mut p) = (Inputs::default(), victris_engine::pvnet::Pass::default());
                    for (r, other) in l {
                        assert!(r.s.since.who < 2);
                        encode(e, &r.s, 1 - r.s.since.who as usize, &mut x);
                        f.hidden(&x, &mut p);
                        *other = p.g;
                    }
                });
            }
        });
        part(&mut train);
        part(&mut held);
    }
    let len = net.layout().len;
    if init.is_empty() {
        // every kind of turn starts at its overall share of the searches (see aztrain)
        let mut share = vec![1e-4f64; CLASSES];
        for p in train.iter().step_by(7).flat_map(|r| r.0.pol.iter()) {
            let sum: u32 = p.iter().map(|v| *v as u32).sum();
            (0..CLASSES).for_each(|c| share[c] += p[c] as f64 / sum.max(1) as f64);
        }
        let all: f64 = share.iter().sum();
        let pb = net.layout().pb;
        (0..CLASSES).for_each(|c| net.w[pb + c] = (share[c] / all).ln() as f32);
    }
    if args.iter().any(|a| a == "--check") {
        // the same slopes as loss_grad's, one position at a time?
        let rs: Vec<(Sample, f32)> = train.iter().step_by((train.len() / 61).max(1)).take(61).cloned().collect();
        let (mut a, mut b) = (vec![0.0f32; len], vec![0.0f32; len]);
        let s = many(&net, &e, &rs, lambda, pw, &mut Room::default(), Some(&mut a));
        let mut sc = Scratch::default();
        let (mut v, mut p) = (0.0, 0.0);
        for (r, _) in &rs {
            let l = loss_grad(&net, &e, r, lambda, pw, &mut sc, Some(&mut b));
            (v, p) = (v + l.value as f64, p + l.policy as f64);
        }
        let big = b.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let off = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        println!("check: value loss {:.6} v {:.6}, moves loss {:.6} v {:.6}, largest slope {big:.4}, largest difference {off:.7}", s.value, v, s.policy, p);
        assert!(off < 1e-4 * big.max(1.0));
        return;
    }
    println!("owntrain: {} positions ({} held out) from {games} games in {} files, network {}x{}, {epochs} epochs, {} mirror images", train.len() + held.len(), held.len(), files.len(), net.h1, net.h2, images.len());
    let result = args.iter().any(|a| a == "--result"); // held-out games also against how they ended alone, whatever --lambda teaches
    let check_on = |net: &PvNet, lambda: f32| -> Sum {
        std::thread::scope(|sc| {
            let hs: Vec<_> = held.chunks(held.len().div_ceil(threads).max(1)).map(|part| {
                let e = &e;
                sc.spawn(move || {
                    let (mut sum, mut m) = (Sum::default(), Room::default());
                    part.chunks(64).for_each(|c| sum.merge(&many(net, e, c, lambda, pw, &mut m, None)));
                    sum
                })
            }).collect();
            let mut all = Sum::default();
            hs.into_iter().for_each(|h| all.merge(&h.join().unwrap()));
            all
        })
    };
    let check = |net: &PvNet| check_on(net, lambda);
    println!("  before: held out: {}", check(&net).line());
    if result {
        println!("  before: by the result alone: {}", check_on(&net, 0.0).line());
    }
    let (mut m, mut v) = (vec![0.0f32; len], vec![0.0f32; len]);
    let mut order: Vec<u32> = (0..train.len() as u32).collect();
    let mut step = 0i32;
    let started = std::time::Instant::now();
    if surprise > 0.0 {
        let part = train.len().div_ceil(threads);
        let far: Vec<f32> = std::thread::scope(|sc| {
            let hs: Vec<_> = train.chunks(part).map(|rs| { let (net, e) = (&net, &e); sc.spawn(move || {
                let mut sc = Scratch::default();
                rs.iter().map(|(r, _)| { let l = loss_grad(net, e, r, lambda, pw, &mut sc, None); (l.policy - l.policy_floor).max(0.0) }).collect::<Vec<f32>>()
            }) }).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let mean = far.iter().map(|v| *v as f64).sum::<f64>() / far.len() as f64;
        order.clear();
        for (i, f) in far.iter().enumerate() {
            let n = (1.0 - surprise) + surprise * *f as f64 / mean;
            order.extend(std::iter::repeat_n(i as u32, n as usize + (rng.unit() < n.fract()) as usize));
        }
        let seen: std::collections::HashSet<u32> = order.iter().copied().collect();
        println!("  surprise: {mean:.4} on average, {} of {} positions come up, {} times in all ({:.1} s)", seen.len(), train.len(), order.len(), started.elapsed().as_secs_f64());
    }
    for epoch in 0..epochs {
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        let lr = if epoch * 3 >= epochs * 2 { lr0 * 0.3 } else { lr0 };
        let draw = rng.next();
        let mut grads: Vec<Vec<f32>> = (0..threads).map(|_| vec![0.0f32; len]).collect();
        let first_step = step;
        let seen = {
            let (net_s, m_s, v_s) = (Shared(&mut net), Shared(&mut m), Shared(&mut v));
            let grads_s: Vec<Shared<Vec<f32>>> = grads.iter_mut().map(|g| Shared(g as *mut _)).collect();
            let (train, order, e, sym, images, barrier) = (&train, &order, &e, &sym, &images, &Barrier::new(threads));
            let (net_s, m_s, v_s, grads_s) = (&net_s, &m_s, &v_s, &grads_s);
            std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads).map(|t| sc.spawn(move || {
                    let (mut sum, mut room, mut rs) = (Sum::default(), Room::default(), Vec::with_capacity(batch));
                    let range = len * t / threads..len * (t + 1) / threads;
                    for (k, ids) in order.chunks(batch).enumerate() {
                        let part = &ids[ids.len() * t / threads..ids.len() * (t + 1) / threads];
                        rs.clear();
                        for &i in part {
                            let k = images[((draw ^ (i as u64).wrapping_mul(0x9E3779B97F4A7C15)) >> 33) as usize % images.len()];
                            let (r, other) = &train[i as usize];
                            rs.push((if k == 0 { r.clone() } else { sym.image(k, r) }, *other));
                        }
                        // between the barriers nobody writes the weights here, and each thread has its own slopes
                        let grad = unsafe { grads_s[t].get() };
                        grad.fill(0.0);
                        sum.merge(&many(unsafe { net_s.get() }, e, &rs, lambda, pw, &mut room, Some(grad)));
                        barrier.wait();
                        // and here each thread writes its own stretch of the weights
                        let (w, m, v) = unsafe { (&mut net_s.get().w[range.clone()], &mut m_s.get()[range.clone()], &mut v_s.get()[range.clone()]) };
                        let g: Vec<&[f32]> = grads_s.iter().map(|g| &unsafe { g.get() }[range.clone()]).collect();
                        let at = first_step + k as i32 + 1;
                        let (c1, c2) = (1.0 / (1.0 - 0.9f32.powi(at)), 1.0 / (1.0 - 0.999f32.powi(at)));
                        let scale = 1.0 / ids.len() as f32;
                        let mut sums = [0.0f32; 256];
                        for from in (0..w.len()).step_by(256) {
                            let n = (w.len() - from).min(256);
                            sums[..n].copy_from_slice(&g[0][from..from + n]);
                            g[1..].iter().for_each(|g| sums[..n].iter_mut().zip(&g[from..from + n]).for_each(|(s, g)| *s += *g));
                            for (((w, m), v), s) in w[from..from + n].iter_mut().zip(&mut m[from..from + n]).zip(&mut v[from..from + n]).zip(&sums[..n]) {
                                let g = *s * scale;
                                *m = 0.9 * *m + 0.1 * g;
                                *v = 0.999 * *v + 0.001 * g * g;
                                *w -= lr * (*m * c1) / ((*v * c2).sqrt() + eps);
                            }
                        }
                        barrier.wait();
                    }
                    sum
                })).collect();
                let mut all = Sum::default();
                hs.into_iter().for_each(|h| all.merge(&h.join().unwrap()));
                all
            })
        };
        step += order.len().div_ceil(batch) as i32;
        println!("  epoch {} ({:.1} s): training: {}\n      held out: {}", epoch + 1, started.elapsed().as_secs_f64(), seen.line(), check(&net).line());
        if result {
            println!("      by the result alone: {}", check_on(&net, 0.0).line());
        }
    }
    let note = serde_json::json!({ "positions": train.len(), "games": games, "epochs": epochs, "lr": lr0, "lambda": lambda, "ahead": ahead, "surprise": surprise, "init": init, "isolation": true, "versus": versus });
    let part = format!("{out}.part");
    net.one_ages();
    net.save(std::path::Path::new(&part), &note).expect("cannot write the network");
    std::fs::rename(&part, &out).expect("cannot move the network into place");
    println!("owntrain: wrote {out}");
}
