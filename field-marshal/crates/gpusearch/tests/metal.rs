//! The kernels on the GPU against the same functions as C++ (which `kernels.rs` holds against the engine), on every fifth position of searched trees: the turns
//! played, the values, the lists of turns. And a GPU that gives no answer. Says so and passes where there is no such GPU.
//! GPUSEARCH_NETS: another folder of networks. GPUSEARCH_MODELS: the folder of the Neural Engine's models of the same networks, which is checked the same way.

mod common;
use common::{adds_up, best, net, tables, Noted, MAPS};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::offers::{Offers, EVEN};
use victris_engine::pvnet::{Inputs, Pass, CLASSES, IN_SOON};
use victris_engine::state::Since;
use victris_engine::Engine;
use victris_gpusearch::chip::{first_shares, open, Chip, Lost, Room, NONE};
use victris_gpusearch::lines::{Lines, Not, Rules};
use victris_gpusearch::{cores, cpu, CAPIN, LISTS, OUT};

/// While it is set no answer counts.
static SILENT: AtomicBool = AtomicBool::new(false);
/// (few boards kept, so that they take each other's places all the time)
fn room() -> Room { Room { known: 16_384, ..Room::new(40_000) } }

#[test]
fn positions_are_worked_out_as_the_processor_does() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let maps = || nets.iter().zip(&engines).map(|(n, e)| (n, tables(e))).collect::<Vec<_>>();
    match open(maps(), &room(), 512, &SILENT) {
        Ok(chip) => check(chip),
        Err(why) => println!("nothing to check on this machine: {why}"),
    }
    if let Ok(models) = std::env::var("GPUSEARCH_MODELS") {
        println!("the Neural Engine runs the network:");
        check(cores::open(maps(), &room(), models.as_ref(), 4, 0, &SILENT).unwrap());
    }
}

fn check(chip: impl Chip) {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let mut l = Lines::new(Noted::new(chip), &Rules::new(1024, room().positions, room().turns));
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    for m in 0..3 {
        let (e, net, map) = (&engines[m], &nets[m], MAPS[m]);
        let mut check = tables(e);
        // (from the start of a match, and from ticks on, where its own search has led it)
        let mut s = e.new_match(5);
        let (mut looked, mut ends, mut worst) = (0, 0, [0f32; 2]);
        // positions with how long ago things were seen, and the most that this changes a value
        let (mut told_since, mut moved) = (0, 0f32);
        for turn in 0..6 {
            // (half of the searches begin with one fighter's knowledge, by turns, so the network is told how long ago it saw things)
            if turn % 2 == 1 {
                s.since = Since { other: s.tick as i16 - 7, ..Since::new(turn / 2 % 2) };
                s.since.pads[turn / 2] = s.tick as i16 - 23;
            } else {
                s.since = Since::NOBODY;
            }
            let offers = Offers { corner: turn % 3 != 0, dodge: turn % 3 != 1, dodge_into: turn > 2, ..Offers::default() };
            l.plant(m, &s, &offers).unwrap();
            assert_eq!(l.run(12_000, None, 2 + turn as usize % 3, None), Ok(12_000));
            adds_up(&l);
            check.pack(&s).unwrap();
            let (best, aims, said) = (best(&l.root()), *l.chip.aims(), l.chip.said.clone());
            let (pos, acts) = l.chip.store();
            for (i, (ask, got)) in said.iter().enumerate().step_by(5) {
                let at = pos[ask.id as usize];
                looked += 1;
                if ask.from != NONE {
                    assert_eq!(cpu::step(&check, &[pos[ask.from as usize]], &[ask.code])[0], at, "{map} position {i}: the turns {:?} played", ask.code);
                }
                assert_eq!(got.result, at.result as u32);
                if got.result != 0 {
                    ends += 1;
                    continue;
                }
                let (idx, val, cnt) = cpu::encode(&check, &[at]);
                let mut out = vec![0f32; 2 * OUT];
                let mut without = [0f32; 2];
                for v in 0..2 {
                    let k = cnt[v] as usize;
                    (x.n, x.n0, x.n1, x.n2) = (k, k, k, k);
                    x.idx[..k].copy_from_slice(&idx[v * CAPIN..][..k]);
                    x.val[..k].copy_from_slice(&val[v * CAPIN..][..k]);
                    net.forward(&x, &mut p);
                    out[v * OUT] = p.g;
                    out[v * OUT + 1..][..CLASSES].copy_from_slice(&p.logits);
                    without[v] = p.g;
                    let old = (0..k).filter(|i| (x.idx[*i] as usize) < IN_SOON).count();
                    if old < k {
                        // (those inputs come last)
                        assert!(x.idx[old..k].iter().all(|i| *i as usize >= IN_SOON));
                        (x.n, x.n0, x.n1, x.n2) = (old, old, old, old);
                        net.hidden(&x, &mut p);
                        without[v] = p.g;
                        told_since += v;
                    }
                }
                // half floats there, whole ones here
                worst[0] = worst[0].max((((out[0] - out[OUT]) * 0.5).tanh() - got.v).abs());
                moved = moved.max((((out[0] - out[OUT]) * 0.5).tanh() - ((without[0] - without[1]) * 0.5).tanh()).abs());
                // the answer has the shares that its lists begin with, to the last digit but one: all that the core's loop reads of most lists
                for (a, b) in got.first.as_flattened().iter().zip(first_shares(got, acts).as_flattened()) { assert!(a.abs_diff(*b) <= 1, "{got:?}: {a:x} and {b:x}"); }
                let (codes, priors, len) = cpu::lists(&check, &[at], &aims, &out, EVEN);
                for v in 0..2 {
                    let mut want: Vec<_> = (v * LISTS..v * LISTS + len[v] as usize).map(|k| (codes[k], priors[k])).collect();
                    let mut have: Vec<_> = acts[got.acts[v] as usize..][..got.len[v] as usize].iter().map(|a| (a.code, a.prior)).collect();
                    assert!(have.windows(2).all(|w| w[0].1 >= w[1].1), "{map} position {i}: the list is not in order");
                    want.sort_by_key(|t| t.0);
                    have.sort_by_key(|t| t.0);
                    assert!(want.iter().map(|t| t.0).eq(have.iter().map(|t| t.0)), "{map} position {i}: other turns for fighter {v}");
                    worst[1] = want.iter().zip(&have).map(|(a, b)| (a.1 - b.1).abs()).fold(worst[1], f32::max);
                }
            }
            for _ in 0..12 {
                if s.result.is_none() {
                    e.step(&mut s, &best);
                }
            }
            if s.result.is_some() {
                s = e.new_match(looked as i64);
            }
        }
        println!("{map}: {looked} positions as the processor has them, {ends} of them the end of a game; values off by at most {:.4}, shares by {:.4}", worst[0], worst[1]);
        println!("{map}: {told_since} of them with how long ago things were seen, which changes a value by up to {moved:.4}");
        assert_eq!(told_since > 0, net.reads_since());
        assert!(looked > 5000 && worst[0] < 0.01 && worst[1] < 0.01, "{map}: {looked} positions, values off by up to {}, shares by {}", worst[0], worst[1]);
        silences(&mut l, m, &engines[m]);
    }
}

/// It falls silent in the middle of a search, with batches out that it goes on working on: the search says so, and is of use again once they have ended, with none
/// of them in its tree. Silent only from just before the end on, a search ends on time all the same, and goes on from there or from another position.
fn silences<C: Chip>(l: &mut Lines<C>, m: usize, e: &Engine) {
    let (s, offers, ms) = (e.new_match(9), Offers::default(), Duration::from_millis);
    let silent_after = |wait: Duration, run: &mut dyn FnMut()| std::thread::scope(|t| {
        t.spawn(move || {
            std::thread::sleep(wait);
            SILENT.store(true, Relaxed);
        });
        run()
    });
    for _ in 0..3 {
        l.plant(m, &s, &offers).unwrap();
        assert_eq!((l.run(3000, None, 3, None), l.visits()), (Ok(3000), 3000));
        adds_up(l);
        // (no time to end by: it gives the chip up)
        silent_after(ms(20), &mut || assert_eq!(l.run(u32::MAX, None, 3, None), Err(Lost)));
        assert!(!l.recover() && l.visits() >= 3000);
        assert_eq!(l.plant(m, &s, &offers), Err(Not::Lost));
        SILENT.store(false, Relaxed);
        let back = Instant::now();
        while !l.recover() { assert!(back.elapsed() < ms(5000), "{}: its batches never ended", MAPS[m]); }
    }
    let mut late = Vec::new();
    for again in [true, false, true] {
        l.plant(m, &s, &offers).unwrap();
        let until = Instant::now() + ms(100);
        silent_after(ms(80), &mut || assert!(l.run(u32::MAX, Some(until), 3, None).is_ok(), "a late answer is no lost one"));
        late.push(until.elapsed());
        SILENT.store(false, Relaxed);
        if again { l.plant(m, &e.new_match(4), &offers).unwrap(); }
        assert_eq!(l.run(1000, None, 3, None), Ok(1000));
        adds_up(l);
    }
    // (all within 25 ms on a machine that does nothing else, two of three within 100 on one that does)
    late.sort();
    assert!(late[1] < ms(100), "{}: they ended {late:?} after their time", MAPS[m]);
}
