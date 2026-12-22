// games_cpu FILE KIND R M N: one CPU core on the noted games, with the solver's own `lp_game` (copied from grow3.rs), and
// the same steps as the GPU's in 32-bit numbers.
#![allow(dead_code)]
/// What the row mix `x` holds against every column, and the most the column mix `y` gives to
/// any row: the game's worth lies between the two, and they meet when both mixes are right.
fn holds_between(m: &[f64], nr: usize, nc: usize, x: &[f64], y: &[f64]) -> (f64, f64) {
    let lo = (0..nc).map(|b| (0..nr).map(|a| x[a] * m[a * nc + b]).sum::<f64>()).fold(f64::INFINITY, f64::min);
    let hi = (0..nr).map(|a| (0..nc).map(|b| y[b] * m[a * nc + b]).sum::<f64>()).fold(f64::NEG_INFINITY, f64::max);
    (lo, hi)
}

/// The game with our worth `m[a * nc + b]` for our row `a` against their column `b`, neither
/// seeing the other's choice: its worth, our best mix of rows and their best mix of columns.
/// Solved exactly as a linear program (simplex on the column side, our mix from the duals).
fn lp_game(m: &[f64], nr: usize, nc: usize) -> (f64, Vec<f64>, Vec<f64>) {
    if nr == 1 {
        let (mut b, mut v) = (0, f64::INFINITY);
        for j in 0..nc {
            if m[j] < v {
                (b, v) = (j, m[j]);
            }
        }
        let mut y = vec![0.0; nc];
        y[b] = 1.0;
        return (v, vec![1.0], y);
    }
    if nc == 1 {
        let (mut a, mut v) = (0, f64::NEG_INFINITY);
        for i in 0..nr {
            if m[i] > v {
                (a, v) = (i, m[i]);
            }
        }
        let mut x = vec![0.0; nr];
        x[a] = 1.0;
        return (v, x, vec![1.0]);
    }
    // a row that holds its worth against every column, met by a column that gives no more to
    // any row: the answer without mixing
    {
        let (mut lo, mut la) = (f64::NEG_INFINITY, 0);
        for a in 0..nr {
            let v = m[a * nc..(a + 1) * nc].iter().copied().fold(f64::INFINITY, f64::min);
            if v > lo {
                (lo, la) = (v, a);
            }
        }
        let (mut hi, mut hb) = (f64::INFINITY, 0);
        for b in 0..nc {
            let v = (0..nr).map(|a| m[a * nc + b]).fold(f64::NEG_INFINITY, f64::max);
            if v < hi {
                (hi, hb) = (v, b);
            }
        }
        if hi - lo <= 1e-12 {
            let (mut x, mut y) = (vec![0.0; nr], vec![0.0; nc]);
            x[la] = 1.0;
            y[hb] = 1.0;
            return (lo, x, y);
        }
    }
    // solved, then checked: our mix must hold the worth against every column and their mix must
    // give no row more. A solve that fails the check is done again another way.
    LP_COUNT[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut best: Option<(f64, (f64, Vec<f64>, Vec<f64>))> = None;
    for (way, (bland, nudge)) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
        let (v, x, y) = simplex(m, nr, nc, bland, nudge);
        let (lo, hi) = holds_between(m, nr, nc, &x, &y);
        let gap = hi - lo;
        if gap.is_finite() && gap <= 1e-7 && (v - lo).abs() <= 1e-6 {
            if way > 0 {
                LP_COUNT[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return (v, x, y);
        }
        if gap.is_finite() && best.as_ref().map_or(true, |b| gap < b.0) {
            best = Some((gap, ((lo + hi) / 2.0, x, y)));
        }
    }
    LP_COUNT[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    match best {
        Some((gap, out)) => {
            let worst = LP_WORST.load(std::sync::atomic::Ordering::Relaxed);
            if (gap * 1e6) as u64 > worst {
                LP_WORST.store((gap * 1e6) as u64, std::sync::atomic::Ordering::Relaxed);
            }
            out
        }
        None => (0.0, vec![1.0 / nr as f64; nr], vec![1.0 / nc as f64; nc]),
    }
}

/// Games solved by the simplex, those that needed a second way, those no way got right, and
/// the largest gap left in one of those (millionths of an hp).
static LP_COUNT: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
static LP_WORST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The simplex on the column side (our mix from the duals). `bland`: the first column that
/// improves enters and ties leave by lowest index, which cannot go round in circles; `nudge`:
/// each row's limit is moved by a tiny, different amount so that no two ties are exact.
fn simplex(m: &[f64], nr: usize, nc: usize, bland: bool, nudge: bool) -> (f64, Vec<f64>, Vec<f64>) {
    let mn = m.iter().copied().fold(f64::INFINITY, f64::min);
    let shift = 1.0 - mn;
    let w = nc + nr + 1;
    let mut t = vec![0.0f64; (nr + 1) * w];
    for a in 0..nr {
        for b in 0..nc {
            t[a * w + b] = m[a * nc + b] + shift;
        }
        t[a * w + nc + a] = 1.0;
        t[a * w + w - 1] = if nudge { 1.0 + 1e-9 * (1.0 + ((a * 7919) % 1009) as f64 / 1009.0) } else { 1.0 };
    }
    for b in 0..nc {
        t[nr * w + b] = -1.0;
    }
    let mut basis: Vec<usize> = (0..nr).map(|a| nc + a).collect();
    let mut iters = 0usize;
    let cap = 50 * (nr + nc) + 1000;
    loop {
        let mut enter = None;
        if bland {
            enter = (0..w - 1).find(|j| t[nr * w + j] < -1e-9);
        } else {
            let mut best = -1e-9;
            for j in 0..w - 1 {
                if t[nr * w + j] < best {
                    best = t[nr * w + j];
                    enter = Some(j);
                }
            }
        }
        let Some(en) = enter else { break };
        let mut leave: Option<usize> = None;
        let mut ratio = f64::INFINITY;
        for i in 0..nr {
            let v = t[i * w + en];
            if v > 1e-9 {
                let q = t[i * w + w - 1].max(0.0) / v;
                if q < ratio - 1e-12 || (q <= ratio + 1e-12 && leave.map_or(true, |l| basis[i] < basis[l])) {
                    ratio = ratio.min(q);
                    leave = Some(i);
                }
            }
        }
        let Some(lv) = leave else { break };
        let p = t[lv * w + en];
        for j in 0..w {
            t[lv * w + j] /= p;
        }
        for i in 0..=nr {
            if i != lv {
                let f = t[i * w + en];
                if f != 0.0 {
                    for j in 0..w {
                        t[i * w + j] -= f * t[lv * w + j];
                    }
                }
            }
        }
        basis[lv] = en;
        iters += 1;
        if iters > cap {
            break;
        }
    }
    let total = t[nr * w + w - 1];
    let v = 1.0 / total;
    let mut y = vec![0.0; nc];
    for (i, b) in basis.iter().enumerate() {
        if *b < nc {
            y[*b] = (t[i * w + w - 1] * v).max(0.0);
        }
    }
    let mut x: Vec<f64> = (0..nr).map(|a| (t[nr * w + nc + a] * v).max(0.0)).collect();
    let (sx, sy): (f64, f64) = (x.iter().sum(), y.iter().sum());
    x.iter_mut().for_each(|p| *p /= sx);
    y.iter_mut().for_each(|p| *p /= sy);
    (v - shift, x, y)
}


#[derive(Clone, Copy)]
struct G { at: usize, m: usize, n: usize }
/// The GPU's way (`by_lane` in games.metal), for one core: proven bounds.
fn small(a: &[f32], m: usize, n: usize, steps: usize, t: &mut Vec<f32>) -> (f32, f32) {
    let w = (n + 1).next_multiple_of(4);
    let (mut low, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in a { low = low.min(*v); top = top.max(*v); }
    let scale = 1.0 / (top - low);
    t.clear(); t.resize((m + 1) * w, 0.0);
    let (mut row, mut col) = ([0u16; 256], [0u16; 256]);
    for i in 0..m {
        for (o, v) in t[i * w..i * w + n].iter_mut().zip(&a[i * n..i * n + n]) { *o = (*v - low) * scale + 1.0; }
        t[i * w + n] = 1.0;
        row[i] = 1000 + i as u16;
    }
    for j in 0..n { t[m * w + j] = -1.0; col[j] = j as u16; }
    let mut p_row = [0f32; 260];
    for _ in 0..steps {
        let (mut q, mut best) = (usize::MAX, -1e-6f32);
        for (j, v) in t[m * w..m * w + n].iter().enumerate() { if *v < best { best = *v; q = j; } }
        if q == usize::MAX { break; }
        let (mut p, mut ratio) = (usize::MAX, f32::INFINITY);
        for i in 0..m {
            let v = t[i * w + q];
            if v > 1e-5 { let r = t[i * w + n].max(0.0) / v; if r < ratio { ratio = r; p = i; } }
        }
        if p == usize::MAX { break; }
        let inv = 1.0 / t[p * w + q];
        for (o, v) in p_row[..w].iter_mut().zip(&mut t[p * w..p * w + w]) { *v *= inv; *o = *v; }
        for i in 0..=m {
            if i == p { continue; }
            let r = &mut t[i * w..i * w + w];
            let f = r[q];
            for (o, v) in r.iter_mut().zip(&p_row[..w]) { *o = (-f).mul_add(*v, *o); }
            r[q] = -f * inv;
        }
        t[p * w + q] = inv;
        std::mem::swap(&mut row[p], &mut col[q]);
    }
    let (mut x, mut y, mut up) = ([0f32; 256], [0f32; 256], [0f32; 256]);
    let (mut sx, mut sy) = (0f32, 0f32);
    for i in 0..m { if row[i] < 1000 { let v = t[i * w + n].max(0.0); y[row[i] as usize] = v; sy += v; } }
    for j in 0..n { if col[j] >= 1000 { let v = t[m * w + j].max(0.0); x[col[j] as usize - 1000] = v; sx += v; } }
    let mut hi = f32::NEG_INFINITY;
    for i in 0..m {
        let r = &a[i * n..i * n + n];
        let mut s = [0f32; 4];
        for (k, v) in r.iter().enumerate() { s[k & 3] = y[k].mul_add(*v - low, s[k & 3]); }
        for (o, v) in up[..n].iter_mut().zip(r) { *o = x[i].mul_add(*v - low, *o); }
        hi = hi.max(s.iter().sum());
    }
    let lo = up[..n].iter().copied().fold(f32::INFINITY, f32::min);
    let u = f32::EPSILON / 2.0;
    let (lo, hi) = (lo / sx * (1.0 - (2 * m + 6) as f32 * u), hi / sy * (1.0 + (2 * n + 6) as f32 * u));
    (lo + low - u * (lo.abs() + low.abs()), hi + low + u * (hi.abs() + low.abs()))
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize| a[i].parse::<usize>().unwrap();
    let b = std::fs::read(&a[1]).unwrap();
    let (kind, r, mm, nn) = (num(2), num(3), num(4), num(5));
    let u = |p: usize| u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as usize;
    let (mut g, mut c, mut p) = (Vec::new(), Vec::<f64>::new(), 0);
    while p + 16 <= b.len() {
        let (k, t, m, n) = (u(p), u(p + 4), u(p + 8), u(p + 12));
        p += 16;
        if p + 8 * m * n > b.len() { break; }
        let q = p;
        p += 8 * m * n;
        if k != kind || (r > 0 && t != r) || m > mm || n > nn { continue; }
        let v: Vec<f64> = b[q..p].chunks(8).map(|v| f64::from_le_bytes(v.try_into().unwrap()) as f32 as f64).collect();
        let lo = v.chunks(n).map(|r| r.iter().copied().fold(1e9, f64::min)).fold(-1e9, f64::max);
        let hi = (0..n).map(|j| (0..m).map(|i| v[i * n + j]).fold(-1e9, f64::max)).fold(1e9, f64::min);
        if hi - lo < 1e-9 { continue; }
        g.push(G { at: c.len(), m, n });
        c.extend(v);
    }
    let f: Vec<f32> = c.iter().map(|v| *v as f32).collect();
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let mut worst = (0f64, 0f64, 0usize);
    let exact: Vec<f64> = g.iter().map(|g| lp_game(&c[g.at..g.at + g.m * g.n], g.m, g.n).0).collect();
    if let Some(f) = a.get(6) { std::fs::write(f, exact.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap(); }
    if mm > 256 {
        // (too wide for the second way: once, with the solver's own)
        let t0 = std::time::Instant::now();
        let s: f64 = g.iter().map(|g| lp_game(&c[g.at..g.at + g.m * g.n], g.m, g.n).0).sum();
        println!("kind {kind} r {r} up to {mm} by {nn}: {} games; one core: the solver's own simplex {:.1} games/s ({s:.1})", g.len(), g.len() as f64 / t0.elapsed().as_secs_f64());
        return;
    }
    let mut t = Vec::new();
    for _ in 0..7 {
        let t0 = std::time::Instant::now();
        let mut s = 0.0;
        for g in &g { s += lp_game(&c[g.at..g.at + g.m * g.n], g.m, g.n).0; }
        old.push(t0.elapsed().as_secs_f64());
        let t0 = std::time::Instant::now();
        for (k, g) in g.iter().enumerate() {
            let (lo, hi) = small(&f[g.at..g.at + g.m * g.n], g.m, g.n, 48, &mut t);
            s += lo as f64;
            if old.len() == 1 {
                let gap = (hi - lo) as f64;
                worst.0 = worst.0.max((lo as f64 - exact[k]).max(exact[k] - hi as f64));
                worst.2 += (gap <= 0.01) as usize;
            }
        }
        new.push(t0.elapsed().as_secs_f64());
        std::hint::black_box(s);
    }
    old.sort_by(f64::total_cmp); new.sort_by(f64::total_cmp);
    let n = g.len() as f64;
    println!("kind {kind} r {r} up to {mm} by {nn}: {} games; one core: the solver's own simplex {:.3} M games/s, 32-bit steps with bounds {:.3} M/s; within 0.01: {:.4}; an answer outside its bounds by {:.1e} at most", g.len(), n / old[3] / 1e6, n / new[3] / 1e6, worst.2 as f64 / n, worst.0);
}
