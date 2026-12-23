#!/bin/sh
# Builds the checker (bin/audit) with the solver exactly as it stands in bin/grow3.rs: its file
# is copied as a module and a way in added at the end (crates/bot/src/bin/audit/glue.rs).
# MINE=1: the solver plays with the checker's own list of turns in place of its own, to look
# for faults that are not in the list.
set -e
cd "$(dirname "$0")/../.."
mkdir -p target/audit
grep -v '^//!' crates/bot/src/bin/grow3.rs > target/audit/solver.rs
cat crates/bot/src/bin/audit/glue.rs >> target/audit/solver.rs
# (a solver from before its two-tick shortcut has no test of it to switch on)
grep -q '^static FOLD_CHECK' crates/bot/src/bin/grow3.rs || cat >> target/audit/solver.rs <<'R'
static FOLD_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FOLDED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];
R
grep -q '^static SLAB_CHECK' crates/bot/src/bin/grow3.rs || echo 'static SLAB_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);' >> target/audit/solver.rs
grep -q '^static SLABS' crates/bot/src/bin/grow3.rs || echo 'static SLABS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);' >> target/audit/solver.rs
# (nor one from before its groups of shots)
for v in VOLLEYS VOLLEYS_BOUND OFTEN; do
    grep -q "^static $v:" crates/bot/src/bin/grow3.rs || echo "static $v: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);" >> target/audit/solver.rs
done
grep -q '^static PEEK:' crates/bot/src/bin/grow3.rs || cat >> target/audit/solver.rs <<'R'
static PEEK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static PEEKED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];
R
# (its folded pairs take the turns with their parts, or before that the turns alone)
if grep -q '^struct Listed' crates/bot/src/bin/grow3.rs; then
    fold='[ours, theirs].map(|l| std::rc::Rc::new(Listed::new(c.e, l.to_vec())))'
else
    fold='[ours, theirs]'
fi
echo "fn fold_of(c: &Ctx, ours: &[RawTurn], theirs: &[RawTurn], r: u32) -> Fold { Fold::new(c, $fold, r) }" >> target/audit/solver.rs
# (the turns of the last tick as its tables take them, kept and made anew: none where they are `turns`)
if grep -q '^fn last_turns' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
pub fn audit_last(e: &Engine, s: &State, seat: usize) -> Option<(Vec<RawTurn>, u64, i32, bool)> {
    Some(last_turns(e, s, seat, |l| (l.turns.to_vec(), l.digest, l.far, l.pushes)))
}
pub fn audit_list_key(e: &Engine, s: &State, seat: usize, r: u32) -> u128 { list_key(e, s, seat, r) }
R
else
    echo 'pub fn audit_list_key(_: &Engine, _: &State, _: usize, _: u32) -> u128 { 0 }' >> target/audit/solver.rs
    echo 'pub fn audit_last(_: &Engine, _: &State, _: usize) -> Option<(Vec<RawTurn>, u64, i32, bool)> { None }' >> target/audit/solver.rs
fi
# (what a kill counts for on top of the hp left: nothing in a solver from before it could be set)
if grep -q '^pub static KILL:' crates/bot/src/window.rs; then
    echo 'pub fn audit_win(w: i32) { marshal::window::KILL.store(w, std::sync::atomic::Ordering::Relaxed); }' >> target/audit/solver.rs
else
    echo 'pub fn audit_win(w: i32) { if w != 0 { eprintln!("this solver takes a kill for the hp left only") } }' >> target/audit/solver.rs
fi
if grep -q 'pub fn can_die' crates/bot/src/window.rs; then
    echo 'pub fn audit_can_die(k: &Desk, s: &State, r: u32) -> Option<bool> { Some(k.win.can_die(s, r)) }' >> target/audit/solver.rs
else
    echo 'pub fn audit_can_die(_: &Desk, _: &State, _: u32) -> Option<bool> { None }' >> target/audit/solver.rs
fi
# (what it says of the next tick's positions and of the tiles an answer stands on, `grow3 --next 1`)
if grep -q '^fn next_turns' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
/// A position of the next tick, for the fighter named: what the answer says it is sure of there,
/// whether that is all it is worth, and the turns that see to it.
pub type Next = (usize, State, f64, bool, Vec<(RawTurn, f32)>);
/// The worth of `s` to fighter 0, what each side's plan stands on (by side, by tick, the numbers of
/// the tiles), and what the rows of `next_turns` say of the positions they are looked up for, as a
/// bot would: by the fingerprint of each position the first turns can lead to. Two of a fingerprint.
pub fn audit_next(k: &Desk, sh: &Shelves, s: &State, r: u32, budget: f64) -> Option<(f64, Option<[Vec<Vec<usize>>; 2]>, Vec<Next>)> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let v = value(&mut c, s, r);
    if c.stop {
        return None;
    }
    let on = c.kill.whole.clone().map(|w| {
        let l = |q: &Why| q.json()["hit"].as_array().unwrap().iter().map(|t| t.as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as usize).collect()).collect();
        [l(&w[1]), l(&w[0])]
    });
    let mut all = Vec::new();
    for row in next_turns(&mut c, s, r, 0) {
        let seat = row["seat"].as_u64().unwrap() as usize;
        let said: HashMap<String, &serde_json::Value> = row["turns"].as_array().unwrap().iter().map(|t| (t[0].as_str().unwrap().to_string(), t)).collect();
        let Some((mix, _, _)) = known_turn(&c, s, r, seat) else { continue };
        let mut met: HashMap<u128, Vec<State>> = HashMap::new();
        for (m, _) in &mix {
            for t in audit_turns(c.e, s, 1 - seat, r) {
                let st = if seat == 0 { step(&mut c, s, *m, t) } else { step(&mut c, s, t, *m) };
                if st.result.is_some() {
                    continue;
                }
                let (key, sym) = k.win.key(&st, seat, r - 1);
                let of = met.entry(key).or_default();
                let Some(t) = said.get(&format!("{key:032x}")) else { continue };
                if of.len() >= 2 || of.contains(&st) {
                    continue;
                }
                of.push(st);
                let turns = t.as_array().unwrap()[3..].chunks_exact(2).map(|q| (store::unpack(q[0].as_u64().unwrap() as u32, st.fighters[seat].pos, sym), q[1].as_f64().unwrap() as f32)).collect();
                all.push((seat, st, t[1].as_f64().unwrap(), t[2].as_u64() == Some(1), turns));
            }
        }
    }
    Some((v, on, all))
}
R
else
    cat >> target/audit/solver.rs <<'R'
pub type Next = (usize, State, f64, bool, Vec<(RawTurn, f32)>);
pub fn audit_next(_: &Desk, _: &Shelves, _: &State, _: u32, _: f64) -> Option<(f64, Option<[Vec<Vec<usize>>; 2]>, Vec<Next>)> { None }
R
fi
# (of the best mixes the other has, the one that takes most from a fighter that errs)
cat >> target/audit/solver.rs <<'R'
/// The worth of `s` to fighter `x`, the best mix of the other's that is found, the one that takes most where `x`
/// plays one of `errs` (with their odds) in a thousand, and what `real` loses to each of the two.
/// Then for each what the 17 moves give up to it (12: that or more, -1: none such), and the seconds the worth took and the second mix.
pub type Punish = (f64, [Vec<(RawTurn, f64)>; 2], [f64; 2], [f64; 2], [[f64; 17]; 2], [f64; 2]);
pub fn audit_punish(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32, errs: &[(RawTurn, f64)], real: RawTurn, budget: f64) -> Option<Punish> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let c = &mut c;
    let v = value(c, s, r);
    if c.stop {
        return None;
    }
    let t1 = c.t0.elapsed().as_secs_f64();
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, x, r, &mut ours);
    turns(c.e, s, 1 - x, r, &mut theirs);
    let mut at = |t: &RawTurn| ours.iter().position(|q| q == t).unwrap_or_else(|| { ours.push(*t); ours.len() - 1 });
    let set: Vec<(usize, f64)> = errs.iter().map(|(t, w)| (at(t), *w)).collect();
    let real = at(&real);
    let (nr, nc) = (ours.len(), theirs.len());
    let mut cell = Cells::new(nr * nc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let st = step(c, s, ours[i], theirs[j]);
                let v = endworth::gain(c.e, s, &st, r, c.x) as f64 + value(c, &st, r - 1);
                cell.put(i * nc + j, v);
            }
            cell.get(i * nc + j)
        }};
    }
    let (xs, ys) = c.memo.get(&key(s, r)).map(|n| (n.xs.clone(), n.ys.clone())).unwrap_or_default();
    let found: Vec<(usize, f64)> = ys.iter().filter_map(|t| theirs.iter().position(|q| *q == t.0).map(|j| (j, t.1 as f64))).collect();
    let mut rr: Vec<usize> = xs.iter().filter_map(|t| ours.iter().position(|q| *q == t.0)).collect();
    let mut cc: Vec<usize> = found.iter().map(|k| k.0).collect();
    if rr.is_empty() || cc.is_empty() {
        return None;
    }
    let new = loop {
        let forced: Vec<f64> = cc.iter().map(|j| set.iter().map(|(i, w)| w * at!(*i, *j)).sum()).collect();
        let mut m = vec![0.0; rr.len() * cc.len()];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                m[a * cc.len() + b] = (1.0 - SHARE) * at!(*i, *j) + SHARE * forced[b];
            }
        }
        if c.stop {
            return None;
        }
        let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
        let mut mine: Vec<(usize, f64)> = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| (*i, w * (1.0 - SHARE))).collect();
        for (i, w) in &set {
            match mine.iter_mut().find(|k| k.0 == *i) {
                Some(k) => k.1 += SHARE * w,
                None => mine.push((*i, SHARE * w)),
            }
        }
        let part: f64 = forced.iter().zip(&gy).map(|(f, w)| f * w).sum();
        let mut best = [(None, (gv + 1e-7 - SHARE * part) / (1.0 - SHARE)), (None, -(gv - 1e-7))];
        for (z, n) in [(0, nr), (1, nc)] {
            for q in 0..n {
                if (if z == 0 { &rr } else { &cc }).contains(&q) {
                    continue;
                }
                let on: Vec<Meet> = if z == 0 {
                    cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| Meet { odds: *w, ours: ours[q], theirs: theirs[*j], at: q * nc + j }).collect()
                } else {
                    mine.iter().map(|(i, w)| Meet { odds: *w, ours: ours[*i], theirs: theirs[q], at: i * nc + q }).collect()
                };
                let u = beats(c, s, r, if z == 0 { c.x } else { 1 - c.x }, &on, &mut cell, best[z].1, false);
                if c.stop {
                    return None;
                }
                if let Some(u) = u.filter(|u| *u > best[z].1) {
                    best[z] = (Some(q), u);
                }
            }
        }
        if best[0].0.is_none() && best[1].0.is_none() {
            break cc.iter().zip(&gy).filter(|k| *k.1 > 1e-9).map(|(j, w)| (*j, *w)).collect::<Vec<_>>();
        }
        rr.extend(best[0].0);
        cc.extend(best[1].0);
    };
    let mut loss = |mix: &[(usize, f64)], i: usize| -> f64 {
        let all: f64 = mix.iter().map(|k| k.1).sum();
        v - mix.iter().map(|(j, w)| w / all * at!(i, *j)).sum::<f64>()
    };
    let lost = [loss(&found, real), loss(&new, real)];
    let errs = [&found, &new].map(|m| set.iter().map(|(i, w)| w * loss(m, *i)).sum());
    let t2 = c.t0.elapsed().as_secs_f64();
    let mut gives = |c: &mut Ctx| moves_of(c, s, r, v);
    let one = gives(c);
    if let Some(n) = c.memo.get_mut(&key(s, r)) {
        n.ys = new.iter().map(|(j, w)| (theirs[*j], *w as f32)).collect();
    }
    let two = gives(c);
    if c.stop {
        return None;
    }
    Some((v, [found, new].map(|m| m.iter().map(|(j, w)| (theirs[*j], *w)).collect()), lost, errs, [one, two], [t1, t2 - t1]))
}
R
if grep -q '^fn by_move' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
fn moves_of(c: &mut Ctx, s: &State, r: u32, v: f64) -> [f64; 17] {
    by_move(c, s, r, v, 12.0, true)[0].map(|g| match g { Gives::Turn(g, _) => g, Gives::More(g) => g, _ => -1.0 })
}
R
else
    echo 'fn moves_of(_: &mut Ctx, _: &State, _: u32, _: f64) -> [f64; 17] { [-1.0; 17] }' >> target/audit/solver.rs
fi
# (what each move gives up, `grow3 --values`: its number, against the one best mix of the other that was found, and
# against the best mix that punishes the move most: of that turn, and the least of all turns of the move)
if grep -q '^fn by_move' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
pub fn audit_moves(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32, most: f64, kept: f64, budget: f64) -> Option<(f64, Vec<(usize, f64, RawTurn, f64, f64)>)> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let v = value(&mut c, s, r);
    let said = if c.stop { return None } else { by_move(&mut c, s, r, v, most, true)[0] };
    let mut l = Vec::new();
    turns(c.e, s, x, r, &mut l);
    let mut out = Vec::new();
    for (m, g) in said.iter().enumerate() {
        let Gives::Turn(g, q) = g else { continue };
        if *g > kept {
            continue;
        }
        let its = gives_up(&mut c, s, r, *q, v)?;
        let mut least = its;
        for t in l.iter().filter(|t| slot(t) == m && *t != q) {
            if least <= g + 0.01 {
                break;
            }
            least = least.min(gives_up(&mut c, s, r, *t, v)?);
        }
        out.push((m, *g, *q, its, least));
    }
    Some((v, out))
}
R
cat >> target/audit/solver.rs <<'R'
/// What it costs to know of each move what it gives up at least with any attack against the best mix that punishes it most:
/// seconds for the worth, for the numbers of `--values`, for the bare moves, for all turns of the moves whose bare turn
/// loses more than `kept`. And the three numbers of each move (-1: can't be made; 1000: the time ran out).
pub fn audit_price(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32, kept: f64, budget: f64) -> Option<(f64, [f64; 4], Vec<[f64; 3]>)> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let v = value(&mut c, s, r);
    if c.stop {
        return None;
    }
    let t1 = c.t0.elapsed().as_secs_f64();
    let said = by_move(&mut c, s, r, v, 12.0, true)[0];
    let t2 = c.t0.elapsed().as_secs_f64();
    let mut l = Vec::new();
    turns(c.e, s, x, r, &mut l);
    let mut out: Vec<[f64; 3]> = said.iter().map(|g| match g { Gives::Turn(g, _) => [*g, 1000.0, 1000.0], Gives::More(g) => [*g, 1000.0, 1000.0], _ => [-1.0; 3] }).collect();
    let bare = |m: usize| match m { 0 => RawTurn::IDLE, 1..=8 => RawTurn::step(m as u8 - 1), _ => RawTurn::dash(m as u8 - 9) };
    for m in 0..17 {
        // (what the numbers rule out is out)
        if out[m][0] < 0.0 || out[m][0] > kept {
            continue;
        }
        let Some(g) = gives_up(&mut c, s, r, bare(m), v) else { break };
        (out[m][1], out[m][2]) = (g, g);
    }
    let t3 = c.t0.elapsed().as_secs_f64();
    for m in 0..17 {
        if out[m][1] >= 1000.0 || out[m][1] <= kept {
            continue;
        }
        for t in l.iter().filter(|t| slot(t) == m) {
            let Some(g) = gives_up(&mut c, s, r, *t, v) else { out[m][2] = 1000.0; break };
            out[m][2] = out[m][2].min(g);
            if g <= kept {
                break;
            }
        }
    }
    let t4 = c.t0.elapsed().as_secs_f64();
    Some((v, [t1, t2 - t1, t3 - t2, t4 - t3], out))
}
R
else
    echo 'pub fn audit_price(_: &Desk, _: &Shelves, _: &State, _: usize, _: u32, _: f64, _: f64) -> Option<(f64, [f64; 4], Vec<[f64; 3]>)> { None }' >> target/audit/solver.rs
    echo 'pub fn audit_moves(_: &Desk, _: &Shelves, _: &State, _: usize, _: u32, _: f64, _: f64, _: f64) -> Option<(f64, Vec<(usize, f64, RawTurn, f64, f64)>)> { None }' >> target/audit/solver.rs
fi
if [ -n "$MINE" ]; then
    sed 's/^fn every_turn(/fn every_turn_own(/' target/audit/solver.rs > target/audit/t.rs && mv target/audit/t.rs target/audit/solver.rs
    cat >> target/audit/solver.rs <<'R'
fn every_turn(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    crate::plain::list(kept_engine(e), s, seat, r, out)
}
R
fi
# on a branch without the checker's entry in Cargo.toml, add it
grep -q '^audit = \[\]' crates/bot/Cargo.toml || {
    awk '{ print } /^\[features\]$/ { print "audit = []" }' crates/bot/Cargo.toml > target/audit/c.toml && cp target/audit/c.toml crates/bot/Cargo.toml
    printf '\n[[bin]]\nname = "audit"\npath = "src/bin/audit/main.rs"\nrequired-features = ["audit"]\n' >> crates/bot/Cargo.toml
}
cargo build --release -p marshal --features audit --bin audit
