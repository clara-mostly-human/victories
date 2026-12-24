//! How far moves run over their time, and what held them up:
//!   late NETS_FOLDER [MS A MOVE] [MOVES] [ROOM] [BATCHES OUT] [LINES WAITING] [NAME]
//! One line a move that ended more than 5 ms late, then a summary. GPUSEARCH_AHEAD: batches written down ahead.
#[cfg(not(gpusearch))]
fn main() {}
#[cfg(gpusearch)]
fn main() {
    use std::time::{Duration, Instant};
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::PvConfig;
    use victris_engine::Engine;
    use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lead, Lost, SLOTS};
    use victris_gpusearch::game::game;
    use victris_gpusearch::tree::{GAct, GNode};
    use victris_gpusearch::{GAims, GPos, Tables};

    /// seconds this thread has worked
    fn worked() -> f64 {
        extern "C" {
            fn clock_gettime_nsec_np(clock: i32) -> u64;
        }
        unsafe { clock_gettime_nsec_np(16) as f64 * 1e-9 }
    }
    /// the chip with a clock around it
    struct Timed<C> {
        c: C,
        begun: [Instant; SLOTS],
        /// the longest of a move, ms: a hand-over, the part of it off the core, a batch from its hand-over until the core saw it done, a wait beyond its time
        long: [f64; 4],
    }
    impl<C: Chip> Chip for Timed<C> {
        fn turn_to(&mut self, map: usize) { self.c.turn_to(map) }
        fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.c.tree() }
        fn tables(&mut self) -> &mut Tables { self.c.tables() }
        fn aims(&mut self) -> &mut GAims { self.c.aims() }
        fn batch(&self) -> usize { self.c.batch() }
        fn clear(&mut self) { self.c.clear() }
        fn lists_from(&mut self, at: [u32; SLOTS]) { self.c.lists_from(at) }
        fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.c.asks(slot) }
        fn start(&mut self, slot: usize, n: usize) {
            let (t, w) = (Instant::now(), worked());
            self.c.start(slot, n);
            let (took, on) = (t.elapsed().as_secs_f64() * 1e3, (worked() - w) * 1e3);
            self.begun[slot] = t;
            self.long[0] = self.long[0].max(took);
            self.long[1] = self.long[1].max(took - on);
        }
        fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
            if wait <= 0.0 {
                let r = self.c.done(slot, wait);
                if r == Ok(true) { self.long[2] = self.long[2].max(self.begun[slot].elapsed().as_secs_f64() * 1e3); }
                return r;
            }
            let t = Instant::now();
            let r = self.c.done(slot, wait);
            let took = t.elapsed().as_secs_f64();
            self.long[3] = self.long[3].max((took - wait) * 1e3);
            if r == Ok(true) { self.long[2] = self.long[2].max(self.begun[slot].elapsed().as_secs_f64() * 1e3); }
            r
        }
        fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.c.answers(slot) }
        fn back(&mut self) -> bool { self.c.back() }
        fn stay_ready(&mut self) { self.c.stay_ready() }
        fn names(&self) -> bool { self.c.names() }
        fn look_up(&mut self, on: bool) { self.c.look_up(on) }
        fn spared(&mut self) -> f64 { self.c.spared() }
    }

    // (as the bots do, and unlike the other examples: a thread that nobody asks anything of loses its core for 100 ms on a busy machine)
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    if std::env::var_os("LATE_PLAIN").is_none() {
        unsafe { pthread_set_qos_class_self_np(0x21, 0) };
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, moves, room, out, waiting) = (Duration::from_millis(number(1, 200) as u64), number(2, 100) as usize, number(3, 400_000), number(4, 2) as usize, number(5, 2048));
    let name = a.get(6).cloned().unwrap_or_default();
    let map = "columns-21";
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).unwrap().widened();
    let e = Engine::shipped(map);
    let how = FlowHow { most: waiting.max(1024), known: 512 * 1024, together: 8, ..FlowHow::with_room(room) };
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let chip = open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 1024, false, &NEVER).unwrap();
    let mut f = Flow::new(Timed { c: chip, begun: [Instant::now(); SLOTS], long: [0.0; 4] }, &how);
    f.under_way(waiting);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let ticks = 20;
    let played = std::thread::scope(|t| {
        let g = t.spawn(|| game(&e, &net, cfg, ticks));
        while !g.is_finished() {
            f.chip.stay_ready();
            std::thread::sleep(Duration::from_millis(200));
        }
        g.join().unwrap()
    });
    let (mut overs, mut lost, mut lines, mut late_plants) = (Vec::new(), 0, 0u64, 0);
    let (mut batches, mut this) = (0, 0);
    for m in 0..moves {
        let t = m % ticks;
        let s = &played[t].0;
        f.chip.long = [0.0; 4];
        let (begun, w, moved) = (Instant::now(), worked(), f.moved);
        let until = Some(begun + think);
        let kept = t > 0 && f.advance_to(&e, &played[t - 1].0, s, &cfg);
        if !kept && f.plant_by(0, s, &cfg, until).is_err() {
            late_plants += 1;
            while !f.chip.back() { std::thread::sleep(Duration::from_millis(1)); }
            continue;
        }
        let was = if kept { f.batches } else { 0 };
        let ready = begun.elapsed().as_secs_f64() * 1e3;
        match f.run(u32::MAX, until, out, Some(&Lead { e: &e, cfg: &cfg, root: s })) {
            Ok(n) => {
                lines += n as u64;
                this = n;
            }
            Err(_) => {
                lost += 1;
                while !f.chip.back() { std::thread::sleep(Duration::from_millis(1)); }
                // (the tree is gone with it)
                continue;
            }
        }
        batches += f.batches - was;
        let took = begun.elapsed().as_secs_f64();
        let (over, off) = ((took - think.as_secs_f64()) * 1e3, (took - (worked() - w)) * 1e3);
        overs.push(over);
        if std::env::var_os("LATE_ALL").is_some() {
            println!("{name} each {m}: {} lines, over {over:.0} ms, store moved {} times", this, f.moved.0);
        }
        if over > 5.0 {
            println!("{name} move {m}: {over:.1} ms over; off the core {off:.1}; ready to search after {ready:.1}; longest hand-over {:.1}, off the core in it {:.1}; longest batch {:.1}; a wait {:.1} longer than asked; store moved {} times in {:.1} ms", f.chip.long[0], f.chip.long[1], f.chip.long[2], f.chip.long[3], f.moved.0.wrapping_sub(if kept { moved.0 } else { 0 }), (f.moved.1 - if kept { moved.1 } else { 0.0 }) * 1e3);
        }
    }
    overs.sort_by(f64::total_cmp);
    let at = |q: f64| overs[((overs.len() - 1) as f64 * q) as usize];
    println!("{name} SUM {} moves of {} ms: over time middle {:.1}, 90% {:.1}, 99% {:.1}, most {:.1} ms; above 5: {}, above 16: {}, above 25: {}; lost {lost}, planted late {late_plants}; {:.0} lines a move, {:.0} batches a move", overs.len(), think.as_millis(), at(0.5), at(0.9), at(0.99), at(1.0),
        overs.iter().filter(|v| **v > 5.0).count(), overs.iter().filter(|v| **v > 16.0).count(), overs.iter().filter(|v| **v > 25.0).count(), lines as f64 / overs.len() as f64, batches as f64 / overs.len() as f64);
}
