//! The game step on the GPU against the same function as C++, on made-up positions: up to eight shots
//! in every direction from anywhere on the board, a tick on, again and again. Two seconds, and it says
//! how many differ and in how many of the rounds. Says so and passes where there is no such GPU.

use std::sync::atomic::AtomicBool;
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;
use victris_gpusearch::flow::{open, FlowHow, GAsk, PATIENT};
use victris_gpusearch::{cpu, GPos, GShot, Tables, DIRW, REACH, SHOTS};

static NEVER: AtomicBool = AtomicBool::new(false);
const N: usize = 2048;
const ROUNDS: usize = 12;

/// Numbers from 0 to below `n`, the same every time (xorshift).
struct Draw(u64);
impl Draw {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// A position of a game that has gone on for a while, with shots that nobody fired.
fn made_up(t: &mut Tables, e: &Engine, draw: &mut Draw) -> GPos {
    let mut g = t.pack(&e.new_match(draw.below(1000) as i64)).unwrap();
    let (w, h) = (t.rules.w as usize, t.rules.h as usize);
    g.tick = 20 + draw.below(300) as i16;
    let at = (0..2).map(|_| loop {
        let at = (draw.below(w), draw.below(h));
        if t.walls[at.1 * w + at.0] == 0 {
            break at;
        }
    });
    for (f, (x, y)) in g.f.iter_mut().zip(at.collect::<Vec<_>>()) {
        (f.px, f.py) = (x as u8, y as u8);
    }
    g.n_shot = 1 + draw.below(SHOTS) as u8;
    let gun = t.rules.kind_of[0] as u8;
    for s in &mut g.s[..g.n_shot as usize] {
        let (x, y) = (draw.below(w) as u8, draw.below(h) as u8);
        let far = [2, 6, 12, REACH as usize][draw.below(4)];
        let (dx, dy) = loop {
            let d = (draw.below(2 * far + 1) as i32 - far as i32, draw.below(2 * far + 1) as i32 - far as i32);
            if d != (0, 0) {
                break d;
            }
        };
        let dir = (dy + REACH) as usize * DIRW + (dx + REACH) as usize;
        *s = GShot { meta: draw.below(2) as u8 | (draw.below(4) as u8) << 1 | gun << 3, k: draw.below(t.rules.kmax as usize) as u8, px: x, py: y, ox: x, oy: y, dir: dir as u16 };
    }
    g
}

#[test]
fn made_up_shots_fly_on_the_gpu_as_they_do_on_the_processor() {
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{m}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened());
    let engines = maps.map(Engine::shipped);
    let how = FlowHow::with_room(40_000);
    let parts = (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect();
    let mut chip = match open(parts, &how, N, false, &NEVER) {
        Ok(chip) => Some(chip),
        Err(why) => {
            println!("nothing to check on this machine: {why}");
            None
        }
    };
    let (mut draw, mut wrong) = (Draw(0x9e37_79b9_7f4a_7c15), 0);
    for (m, map) in maps.iter().enumerate() {
        let mut t = Tables::new(&engines[m], true).unwrap();
        let from: Vec<GPos> = (0..N).map(|_| made_up(&mut t, &engines[m], &mut draw)).collect();
        // (nobody does anything, and one of them walks)
        let codes: Vec<[u32; 2]> = (0..N).map(|i| [0, if i % 4 == 0 { 2 + draw.below(8) as u32 } else { 0 }]).collect();
        let want = cpu::step(&t, &from, &codes);
        assert!(want.iter().all(|g| g.flags == 0));
        let bounced = from.iter().zip(&want).filter(|(a, b)| b.s[..b.n_shot as usize].iter().any(|s| s.k == 0 && !a.s.contains(s))).count();
        println!("{map}: a shot bounces in {bounced} of {N} positions");
        assert!(bounced > N / 20);
        let Some(chip) = &mut chip else { continue };
        chip.turn_to(m);
        chip.tree().1[..N].copy_from_slice(&from);
        for (i, a) in chip.asks(0)[..N].iter_mut().enumerate() {
            *a = GAsk { id: (N + i) as u32, from: i as u32, code: codes[i] };
        }
        let mut off = vec![0; N];
        let mut seen: Vec<Option<GPos>> = vec![None; N];
        for _ in 0..ROUNDS {
            chip.clear();
            chip.tree().1[N..2 * N].fill(GPos::default());
            chip.start(0, N);
            assert_eq!(chip.done(0, PATIENT), Ok(true));
            for (i, got) in chip.tree().1[N..2 * N].iter().enumerate() {
                if *got != want[i] {
                    off[i] += 1;
                    seen[i] = Some(*got);
                }
            }
        }
        let bad: Vec<usize> = (0..N).filter(|i| off[*i] > 0).collect();
        println!("{map}: {} of {N} positions differ", bad.len());
        for i in bad.iter().take(6) {
            println!("  position {i}, in {} of {ROUNDS} rounds, turns {:?}\n    from      {:?}\n    processor {:?}\n    GPU       {:?}", off[*i], codes[*i], from[*i], want[*i], seen[*i].unwrap());
        }
        wrong += bad.len();
    }
    assert_eq!(wrong, 0, "the GPU plays {wrong} positions otherwise than the processor");
}
