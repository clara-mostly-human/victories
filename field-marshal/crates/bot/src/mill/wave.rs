//! Whole games in waves on the GPU (`victris_gpu::wave`): what the CPU does for them. With `check` it follows
//! every new position with the engine and the store's own fingerprint and names what differs.

use super::*;
use std::sync::atomic::Ordering;
use victris_gpu::wave::{turn, Room, WvState};

fn lead(s: &State, x: usize) -> i32 {
    counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp)
}

/// A position to be worked out for seat `x`.
pub struct Given<'a> {
    pub e: &'static Engine,
    pub win: &'a Window<'static>,
    pub s: State,
    pub x: usize,
}

#[derive(Default, Clone, Debug)]
pub struct Went {
    pub waves: u32,
    pub gpu_ms: f64,
    pub secs: f64,
    /// positions met, by ticks to go, and cells played there
    pub nodes: [u64; 17],
    pub cells: [u64; 17],
    pub worked: [u64; 17],
    pub told: victris_gpu::wave::Told,
    /// positions the engine and the GPU don't agree on, their fingerprints, gains
    pub wrong: [u64; 3],
    pub checked: u64,
}

/// `last`: what a last tick is worth to the seat of position `i`. One worth for each: a floor and a ceiling.
#[allow(clippy::too_many_arguments)]
pub fn solve(all: &[Given], depth: u32, eps: f32, most: u32, room: Room, check: Option<&dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn>>, with_lists: bool, last: &dyn Fn(usize, &State) -> f64) -> Result<(Vec<[f32; 2]>, Went), String> {
    let t0 = Instant::now();
    let mut gpu = LastGpu::open()?;
    gpu.kill = KILL.load(Ordering::Relaxed);
    gpu.depth = depth;
    let mut wins = Windows::default();
    let mut there = Vec::new();
    for g in all {
        let w = world(&mut gpu, &mut wins, g.e, g.win).ok_or("a world the GPU does not hold")?;
        let s = WvState::of(g.e, &g.s, w, g.x).ok_or("a position the GPU does not hold")?;
        there.push((s, g.win.key(&g.s, g.x, depth).0));
    }
    gpu.wave_open(room, &there, depth, eps);
    let mut went = Went::default();
    // (whose map and rules, and the position)
    let mut seen: HashMap<u32, (usize, State, u32)> = all.iter().enumerate().map(|(i, g)| (i as u32, (i, g.s.clone(), depth))).collect();
    let mut first = true;
    let (dump, mut most_kept) = (std::env::var("WAVE_DUMP").ok(), 0);
    while went.waves < most {
        let l = gpu.wave_reset();
        went.gpu_ms += gpu.wave_run(&l)?;
        if gpu.wave_layer(depth)[0] == 0 {
            break;
        }
        went.waves += 1;
        for r in (2..=depth).rev() {
            let l = gpu.wave_down(r);
            went.gpu_ms += gpu.wave_run(&l)?;
            let n = gpu.wave_layer(r);
            went.worked[r as usize] += n[1] as u64;
            went.cells[r as usize] += n[2] as u64;
            went.nodes[r as usize - 1] += n[4] as u64;
            let mut kept: Vec<victris_gpu::GState> = Vec::new();
            let mut whose: Vec<u32> = Vec::new();
            for b in gpu.wave_born(r) {
                let (i, from, _) = &seen[&b.from];
                let (g, i) = (&all[*i], *i);
                let mut st = from.clone();
                let mut t = [RawTurn::IDLE; 2];
                t[g.x] = turn(g.e, b.turns[0], from.fighters[1 - g.x].pos);
                t[1 - g.x] = turn(g.e, b.turns[1], from.fighters[g.x].pos);
                g.e.step(&mut st, &t);
                if check.is_some() {
                    let mine = gpu.wave_state(b.node);
                    let gain = lead(&st, g.x) - lead(from, g.x);
                    let right = WvState::of(g.e, &st, mine.world as u32, g.x);
                    let bad = [right.is_none_or(|w| !w.same(&mine)), g.win.key(&st, g.x, r - 1).0 != b.key, gain != b.gain as i32];
                    went.checked += 1;
                    for (n, b) in went.wrong.iter_mut().zip(bad) {
                        *n += b as u64;
                    }
                    if bad.contains(&true) && first {
                        first = false;
                        eprintln!("WRONG {bad:?} at {} ticks: {:?}\nfrom {from:?}\nturns {t:?}\nengine {right:?}\ngpu {mine:?}", r - 1, b);
                    }
                }
                if r == 2 {
                    if dump.is_some() {
                        kept.push(victris_gpu::to_g(&st).unwrap());
                        whose.push(there[i].0.world as u32 | (g.x as u32) << 8 | 1 << 9);
                    }
                    let v = last(i, &st) as f32;
                    gpu.wave_set(b.node, [v, v]);
                } else {
                    seen.insert(b.node, (i, st, r - 1));
                }
            }
            if let (Some(to), true) = (&dump, kept.len() > most_kept) {
                // (WAVE_DUMP=FOLDER: the last ticks of the wave with the most of them, for `rows.metal`)
                most_kept = kept.len();
                let bytes = |p: *const u8, n: usize| unsafe { std::slice::from_raw_parts(p, n) };
                std::fs::write(format!("{to}/states.bin"), bytes(kept.as_ptr() as *const u8, std::mem::size_of_val(&kept[..]))).unwrap();
                std::fs::write(format!("{to}/world_x.bin"), bytes(whose.as_ptr() as *const u8, 4 * whose.len())).unwrap();
                eprintln!("dumped {} last ticks", kept.len());
            }
            let l = gpu.wave_ask(r);
            went.gpu_ms += gpu.wave_run(&l)?;
        }
        let l: Vec<u32> = (2..=depth).flat_map(|r| gpu.wave_up(r)).collect();
        went.gpu_ms += gpu.wave_run(&l)?;
        went.told = gpu.wave_told();
        if went.told.full != 0 {
            return Err(format!("no room: {:?}", went.told));
        }
        if std::env::var("WAVE_SHOW").is_ok() {
            let v = gpu.wave_bounds(0);
            eprintln!("wave {}: {:?} {:?}", went.waves, v, (1..=depth).rev().map(|r| gpu.wave_layer(r)).collect::<Vec<_>>());
        }
    }
    if let (Some(lists), true) = (check, with_lists) {
        // (are the turns those of the CPU's list?)
        let (mut n, mut bad) = (0, 0);
        for (k, (i, s, r)) in &seen {
            let (g, Some(l)) = (&all[*i], gpu.wave_legal(*k)) else { continue };
            for z in 0..2 {
                let seat = if z == 0 { g.x } else { 1 - g.x };
                let mine: Vec<RawTurn> = l[z].iter().map(|t| turn(g.e, *t, s.fighters[1 - seat].pos)).collect();
                let theirs = lists(*i, s, seat, *r);
                n += 1;
                let more: Vec<_> = mine.iter().filter(|t| !theirs.contains(t)).collect();
                let less: Vec<_> = theirs.iter().filter(|t| !mine.contains(t)).collect();
                let own = |t: &RawTurn| {
                    // (aimed at the tile it is fired from it is no shot)
                    let mut st = *s;
                    let mut both = [RawTurn::IDLE; 2];
                    both[seat] = *t;
                    g.e.step(&mut st, &both);
                    let mut bare = *s;
                    both[seat].attack = victris_engine::turn::AttackIn::None;
                    g.e.step(&mut bare, &both);
                    st.fighters == bare.fighters
                };
                let more: Vec<_> = more.into_iter().filter(|t| !own(t)).collect();
                if !more.is_empty() || !less.is_empty() {
                    bad += 1;
                    if *r > 2 || !less.is_empty() {
                        eprintln!("LISTS {r} ticks seat {seat}: {:?} at {:?} against {:?}\n  only the GPU's {more:?}\n  only the CPU's {less:?}", s.fighters[seat].cd_attack, (s.fighters[seat].pos, s.fighters[seat].state, s.fighters[seat].cd_move, s.fighters[seat].cd_dash), (s.fighters[1 - seat].pos, s.fighters[1 - seat].cd_move, s.fighters[1 - seat].cd_dash));
                    }
                }
            }
        }
        eprintln!("lists of turns that differ: {bad} of {n}");
    }
    went.told = gpu.wave_told();
    went.secs = t0.elapsed().as_secs_f64();
    Ok(((0..all.len() as u32).map(|i| gpu.wave_bounds(i)).collect(), went))
}
