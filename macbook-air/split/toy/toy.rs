// toy MATRICES LINES SIZE SPREAD SETTING... : the search's way of choosing (both fighters by result so far plus prior pull,
// c 1.5, unseen turns 0.2 under the position), on single positions where both choose at once and the results of every
// pair of turns are known. SETTING: FLIGHT,LOSS,APART. Each setting plays its most tried turn against the one-at-a-time
// search's most tried turn, both seats: what it wins a position is what batching is worth there.
struct R(u64);
impl R { fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb); z ^ (z >> 31) } fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 } }
#[derive(Clone, Copy, Default)] struct A { p: f64, n: f64, w: f64 }
fn sel(a: &[A], root: f64, v: f64) -> usize { let r = root.max(1.0).sqrt(); let mut b = (f64::MIN, 0); for (i, x) in a.iter().enumerate() { let q = if x.n > 0.0 { x.w / x.n } else { v - 0.2 }; let u = q + 1.5 * x.p * r / (1.0 + x.n); if u > b.0 { b = (u, i); } } b.1 }
fn mark(a: &mut A, unseen: f64, loss: f64) -> f64 { let q = if a.n > 0.0 { a.w / a.n } else { unseen }; let m = (1.0 - loss) * q - loss; a.n += 1.0; a.w += m; m }
// (most tried turns, shares, pair counts)
fn search(m: &[Vec<f64>], pri: &[Vec<f64>; 2], v: f64, lines: usize, flight: usize, loss: f64, apart: f64, d: &mut R) -> ([usize; 2], [Vec<f64>; 2], f64) {
    let k = m.len(); let mut a = [0, 1].map(|x: usize| pri[x].iter().map(|&p| A { p, n: 0.0, w: 0.0 }).collect::<Vec<_>>());
    let mut pairs = vec![vec![0.0f64; k]; k]; let mut root = 0.0; let mut out: std::collections::VecDeque<(usize, usize, f64, f64)> = Default::default(); let mut stock: Vec<(usize, f64)> = Vec::new();
    let ahead = (apart * flight as f64) as usize;
    for l in 0..lines + flight {
        // the oldest quarter comes back together, as a batch does
        if out.len() >= flight.max(1) || l >= lines { for _ in 0..(flight / 4).max(1) { if let Some((i, j, mi, mj)) = out.pop_front() { let z: f64 = m[i][j]; a[0][i].w += z - mi; let y: f64 = mj; a[1][j].w += -z - y; } } }
        if l >= lines { continue; }
        let i = sel(&a[0], root, v); let mi = mark(&mut a[0][i], v - 0.2, loss);
        let (j, mj) = if ahead == 0 { let j = sel(&a[1], root, -v); (j, mark(&mut a[1][j], -v - 0.2, loss)) } else { while stock.len() <= ahead { let j = sel(&a[1], root, -v); stock.push((j, mark(&mut a[1][j], -v - 0.2, loss))); } let t = (d.next() % stock.len() as u64) as usize; stock.swap_remove(t) };
        root += 1.0; pairs[i][j] += 1.0; out.push_back((i, j, mi, mj));
    }
    for (j, _) in stock { a[1][j].n -= 1.0; }
    let share = [0, 1].map(|x| a[x].iter().map(|t| t.n / root).collect::<Vec<f64>>());
    let top = [0, 1].map(|x| (0..k).max_by(|&p, &q| a[x][p].n.total_cmp(&a[x][q].n)).unwrap());
    let mut mi = 0.0; for i in 0..k { for j in 0..k { let c = pairs[i][j] / root; if c > 0.0 { let (r, s): (f64, f64) = (pairs[i].iter().sum::<f64>() / root, (0..k).map(|t| pairs[t][j]).sum::<f64>() / root); mi += c * (c / (r * s)).ln(); } } }
    (top, share, mi)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let n = |i: usize| a[i].parse::<f64>().unwrap(); let (count, lines, k, spread) = (n(0) as u64, n(1) as usize, n(2) as usize, n(3));
    for s in &a[4..] { let o: Vec<f64> = s.split(',').map(|v| v.parse().unwrap()).chain([0.0; 3]).collect();
        let (mut won, mut sq, mut mis, mut give, mut same) = (0.0, 0.0, 0.0, [0.0; 2], 0.0);
        for t in 0..count { let mut r = R(t * 7919 + 1); let mut m = vec![vec![0.0; k]; k]; for row in &mut m { for c in row.iter_mut() { *c = spread * (r.unit() + r.unit() + r.unit() - 1.5); } }
            let pri = [0, 1].map(|_| { let v: Vec<f64> = (0..k).map(|_| (2.0 * r.unit()).exp()).collect(); let s: f64 = v.iter().sum(); v.iter().map(|x| x / s).collect::<Vec<_>>() });
            let v = m.iter().flatten().sum::<f64>() / (k * k) as f64;
            let one = search(&m, &pri, v, lines, 0, 0.0, 0.0, &mut r); let b = search(&m, &pri, v, lines, o[0] as usize, o[1], o[2], &mut r);
            let w = (m[b.0[0]][one.0[1]] - m[one.0[0]][b.0[1]]) / 2.0; won += w; sq += w * w; mis += b.2; same += (b.0 == one.0) as u32 as f64;
            // what the shares give away to a best reply, both seats
            for (g, x) in [(0, &one.1), (1, &b.1)] { let hi = (0..k).map(|i| (0..k).map(|j| m[i][j] * x[1][j]).sum::<f64>()).fold(f64::MIN, f64::max); let lo = (0..k).map(|j| (0..k).map(|i| m[i][j] * x[0][i]).sum::<f64>()).fold(f64::MAX, f64::min); give[g] += hi - lo; }
        }
        let c = count as f64; println!("{s:>12}: wins {:+.5} +- {:.5} a position against one at a time; same two turns {:.1}%; in step {:.4} nats; shares give away {:.5} (one at a time {:.5})", won / c, 1.96 * (sq / c - (won / c) * (won / c)).sqrt() / c.sqrt(), 100.0 * same / c, mis / c, give[1] / c, give[0] / c);
    }
}
