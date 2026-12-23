//! One search on the whole chip (`joint`): what a move gets at live speed. The core goes down its half of the tree one line at a time, the GPU
//! searches the rest in waves, both on the same position.
//!   joint NETS_FOLDER [MS A MOVE] [MS WAITING] [TICKS A MAP] [WIDTH] [ROOM OF THE WAVES] [ROOM OF THE CORE] [MAPS]
//! JOINT_SET=core=0.9,slices=60,grain=0.1,shared=24,share=0.1,out=2,waiting=2048,batches=2,together=8: other settings. JOINT_BESIDE=2 with JOINT_MODELS=FOLDER:
//! the Neural Engine runs the network for the core's half (`flow::open_beside`), 3: for boards of the waves too (`wave::open`), 1: the core does
//! that while it would only wait. JOINT_NOTES=FILE: what happened when in the third move of each map goes there (`notes.rs`). JOINT_NEW=1: every move with a new tree and no waiting. JOINT_AS_IF=1100: as if the time passed as on a Mac where the core does so many lines a ms (`Joint::as_if`; `1100,1900`: and so many while no wave goes), JOINT_COSTS=0.19,0.00027: and a wave costs that many ms, and that many for each new line, JOINT_TAKES=0.15,0.0004: a batch of the core's comes back after so many ms, and so many for each position; JOINT_OFF=0.01: with the network's numbers off by up to that much for the core's half. JOINT_LINES=400000: so many lines a move, and a fifth of that between two, whatever time they take. JOINT_CHECK=1: after every move
//! the whole tree is gone through (`Waves::adds_up`), and 300 of its ways are played and read again on the core (`Waves::audit`). Without a GPU it
//! runs on the processor, far slower. JOINT_EACH=1: a line for every move. JOINT_SPARE=1 or 2: the search leaves the fast cores to others, as `rank` has it.
//! JOINT_CORES=5 with JOINT_BESIDE=2: so many threads on the slow cores make the batches for the Neural Engine, and the GPU does the waves alone (`cores`); 5h1:
//! they get a fast core while nobody else wants it, 5h0: always. Without a GPU the network is on them too.

use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng};
use victris_engine::Engine;
use victris_gpusearch::cores::{self, Cores, Nets};
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::game::game;
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::wave::{self, Sea, WaveHow, Waves};
use victris_gpusearch::{clock, notes, rank, Tables};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, wait, ticks) = (Duration::from_millis(number(1, 450) as u64), Duration::from_millis(number(2, 100) as u64), number(3, 10));
    let maps: Vec<String> = a.get(7).map_or("arena-21,columns-21,pillars-21", |v| v).split(',').map(|m| m.to_string()).collect();
    let nets: Vec<&'static PvNet> = maps.iter().map(|m| &*Box::leak(Box::new(PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened()))).collect();
    let engines: Vec<_> = maps.iter().map(|m| Engine::shipped(m)).collect();
    let mut wide = WaveHow { width: number(4, 16384), ..WaveHow::with_room(number(5, 2_000_000)) };
    let mut how = JointHow::default();
    let (mut out, mut waiting, mut together) = (2, 2048, 1);
    for (k, v) in std::env::var("JOINT_SET").unwrap_or_default().split(',').filter_map(|w| w.split_once('=')) {
        match k {
            "core" => how.core = v.parse().unwrap(),
            "direct" => how.direct = v != "0",
            "weighs" => how.weighs = v != "0",
            "slices" => how.slices = v.parse().unwrap(),
            "grain" => how.grain = v.parse().unwrap(),
            "shared" => how.shared = v.parse().unwrap(),
            "less" => how.less = v.parse().unwrap(),
            "keeps" => how.keeps = v != "0",
            "little" => how.little = v.parse().unwrap(),
            "pays" => how.pays = v.parse().unwrap(),
            "tries" => how.tries = v.parse().unwrap(),
            "rests" => how.rests = v.parse().unwrap(),
            "ahead" => how.ahead = v.parse().unwrap(),
            "patient" => how.patient = v.parse().unwrap(),
            "guess" => how.guess = v.parse().unwrap(),
            "calm" => how.calm = v.parse().unwrap(),
            "share" => wide.share = v.parse().unwrap(),
            "soon" => wide.soon = v.parse().unwrap(),
            "sink" => wide.sink = v.parse().unwrap(),
            "both" => wide.both = v != "0",
            "out" => out = v.parse().unwrap(),
            "waiting" => waiting = v.parse().unwrap(),
            "together" => together = v.parse().unwrap(),
            "batches" => how.out = v.parse().unwrap(),
            _ => panic!("no setting {k}"),
        }
    }
    let beside = std::env::var("JOINT_BESIDE").map_or(0, |v| v.parse().unwrap());
    let (new, check) = (std::env::var_os("JOINT_NEW").is_some(), std::env::var_os("JOINT_CHECK").is_some());
    let notes = std::env::var("JOINT_NOTES").ok();
    let each = std::env::var_os("JOINT_EACH").is_some();
    let by_lines: Option<u32> = std::env::var("JOINT_LINES").ok().map(|v| v.parse().unwrap());
    // (ms a wave costs, and each new line of it: an M1 Max's)
    let costs: Vec<f64> = std::env::var("JOINT_COSTS").map_or(vec![0.446, 0.000115], |v| v.split(',').map(|c| c.parse().unwrap()).collect());
    let as_if: Option<[f64; 2]> = std::env::var("JOINT_AS_IF").ok().map(|v| { let v: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect(); [v[0], *v.get(1).unwrap_or(&2000.0)] });
    let models = std::env::var("JOINT_MODELS").unwrap_or(a[0].clone());
    let parts: Vec<_> = nets.iter().zip(&engines).map(|(n, e)| (*n, Tables::new(e, true).unwrap())).collect();
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let one = FlowHow { most: waiting, together, known: 512 << 10, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(number(6, 1_200_000)) };
    let leaves: rank::Leaves = std::env::var("JOINT_SPARE").map_or(0, |v| v.parse().unwrap());
    rank::spare_helpers(leaves);
    let cores = std::env::var("JOINT_CORES").ok().map(|v| {
        let (threads, leaves) = v.split_once('h').unwrap_or((&v, "2"));
        (threads.parse::<usize>().expect("a number of threads"), leaves.parse::<rank::Leaves>().expect("0, 1 or 2"))
    });
    let chip = if let Some((threads, leaves)) = cores {
        cores::open(parts.clone(), &one, models.as_ref(), threads, leaves, &NEVER).map(|c| Box::new(c) as Box<dyn Chip + Send>)
            .or_else(|why| if cfg!(target_os = "macos") { Err(why) } else { Cores::new(parts.clone(), &one, 128, Box::new(Nets::new(parts.iter().map(|p| p.0), 128)), threads, 0).map(|c| Box::new(c) as Box<dyn Chip + Send>) })
    } else if beside > 1 { flow::open_beside(parts.clone(), &one, 1024, models.as_ref(), &NEVER) } else { flow::open(parts.clone(), &one, 1024, false, &NEVER) };
    let chip: Box<dyn Chip + Send> = chip.unwrap_or_else(|why| {
        println!("on this processor: {why}");
        let mut chip = flow::Slow::new(parts.clone(), &one, 128, 2);
        chip.off = std::env::var("JOINT_OFF").map_or(0.0, |v| v.parse().unwrap());
        chip.takes = std::env::var("JOINT_TAKES").ok().map(|v| { let v: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect(); [v[0], v[1]] });
        Box::new(chip)
    });
    let sea: Box<dyn Sea + Send> = wave::open(parts.clone(), &wide, [0, 1, 0, 2][beside], models.as_ref()).unwrap_or_else(|why| {
        println!("on this processor: {why}");
        Box::new(wave::Slow::new(parts, &wide))
    });
    let mut core = Flow::new(chip, &one);
    core.chip.look_up(true);
    let mut q = Joint::new(core, Waves::new(sea, &wide), how);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let games: Vec<_> = std::thread::scope(|t| {
        let all: Vec<_> = engines.iter().zip(&nets).map(|(e, net)| t.spawn(move || game(e, net, cfg, ticks as usize))).collect();
        while !all.iter().all(|g| g.is_finished()) {
            q.flow.chip.stay_ready();
            q.waves.sea.stay_ready();
            std::thread::sleep(Duration::from_millis(500));
        }
        all.into_iter().map(|g| g.join().unwrap()).collect()
    });
    #[cfg(target_os = "macos")]
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    let _spare = rank::spare(leaves);
    let mut rng = Rng::new(5);
    let mut wrong = 0;
    for (m, map) in maps.iter().enumerate() {
        // sums over the moves: all lines, the core's, the waves', lines kept, more while waiting, waves, dropped, times told, ms that took, over time
        let mut sum = [0f64; 10];
        let mut why = [0f64; 4];
        let (mut late, mut fewest) = (0f64, u32::MAX);
        q.flow.chip.engine_did();
        let mut nine = [0f64; 4];
        let (mut stood, mut on) = ([0f64; 2], 0f64);
        // times that the waves' store was moved together in the moves and in the waits, and the longest of either in ms; moves that ended without it
        let (mut moved, mut moving, mut rested) = ([0; 2], [0f64; 2], 0);
        for (t, (s, pair)) in games[m].iter().enumerate() {
            let (begun, ran) = (Instant::now(), clock::cpu());
            let kept = t > 0 && !new && q.advance_to(&engines[m], &games[m][t - 1].0, s, &cfg);
            if kept { q.aim(s, &cfg) } else { q.plant_by(m, s, &cfg, None).unwrap(); }
            let (had, was) = (q.visits(), q.waves.told());
            let file = notes.as_ref().filter(|_| t == 2);
            if file.is_some() { notes::begin(); }
            let lead = Lead { e: &engines[m], cfg: &cfg, root: s, net: None };
            let lines = if let Some(rate) = as_if {
                q.waves.toll = Some([costs[0], costs[1], think.as_secs_f64() * 1e3, 0.0]);
                q.join(m, s, &cfg, None).unwrap();
                q.as_if(60, rate, 2, Some(&lead)).unwrap();
                q.waves.toll = None;
                q.visits() - had
            } else if let Some(n) = by_lines {
                q.how.think = think.as_secs_f64();
                q.run(n, None, out, &lead).unwrap()
            } else { q.run(u32::MAX, Some(begun + think), out, &lead).unwrap() };
            on += (clock::cpu() - ran) / think.as_secs_f64() / ticks as f64;
            let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
            if let Some(f) = file { println!("{map}: {} notes", notes::write(f)); }
            for (s, v) in nine.iter_mut().zip(q.flow.chip.engine_did()) { *s += v / ticks as f64; }
            let is = q.waves.told();
            let waves = (is.lines - is.lent) as f64 - if kept { (was.lines - was.lent) as f64 } else { 0.0 };
            (late, fewest) = (late.max(over), fewest.min(lines));
            for (s, v) in sum.iter_mut().zip([lines as f64, q.did.core as f64, waves, if kept { had as f64 } else { 0.0 }, 0.0, (is.waves - if kept { was.waves } else { 0 }) as f64, (is.capped - if kept { was.capped } else { 0 }) as f64, q.did.times as f64, q.did.took * 1e3, over]) { *s += v / ticks as f64; }
            if each { println!("BOTH {map}, move {t}: {lines} lines, core {} waves {waves:.0} in {} waves, stops {}, stood {:.0} ms, {} exchanges ({:.1} ms), waves called {} times, {} kept", q.did.core, is.waves - if kept { was.waves } else { 0 }, q.did.stops, q.did.idle * 1e3, q.did.times, q.did.talked * 1e3, q.did.called, if kept { had } else { 0 }); }
            for (s, n) in stood.iter_mut().zip([q.did.stops as f64, q.did.idle * 1e3]) { *s += n / ticks as f64; }
            (moved[0], moving[0], rested) = (moved[0] + q.did.moved, moving[0].max(q.did.moving * 1e3 / q.did.moved.max(1) as f64), rested + q.did.rested as u32);
            for (s, n) in why.iter_mut().zip(q.did.why) { *s += n as f64 / ticks as f64; }
            if check {
                assert!(q.waves.quiet());
                if let Err(why) = q.agree() {
                    println!("{map}, move {t}: {why}");
                    wrong += 1;
                }
                let a = q.waves.audit(&engines[m], nets[m], &cfg, s, 300, &mut rng);
                if a.faults > 0 { println!("{map}, move {t}: {} of {} positions wrong: {:?}", a.faults, a.positions, a.first); }
                wrong += a.faults;
            }
            if !new && !wait.is_zero() {
                let was = q.waves.moved;
                sum[4] += q.ponder(0, &pair[0], by_lines.map_or(u32::MAX, |n| n / 5), if by_lines.is_some() { None } else { Some(Instant::now() + wait) }, out).unwrap().unwrap_or(0) as f64 / ticks as f64;
                (moved[1], moving[1]) = (moved[1] + q.waves.moved.0 - was.0, moving[1].max((q.waves.moved.1 - was.1) * 1e3));
            }
        }
        println!("{map}, {ticks} moves of {} ms: {:.0} new lines a move ({fewest} at least): the core's half {:.0} ({:.0} more stopped, and it stood idle for {:.0} ms), the waves' {:.0} in {:.0} waves ({:.0} dropped); on top of {:.0} kept, {:.0} more in {} ms of waiting; the halves told each other {:.0} times ({:.0} by the clock, {:.0} as the tree grew, {:.0} as the waves starved, {:.0} as the core ran ahead), {:.2} ms in all; over time by {:.1} ms on average, {late:.1} at most; the waves' store was moved together {} times in the moves, {:.1} ms at most, and {} times in the waits, {:.1} ms at most; {rested} moves had no time left for it",
            think.as_millis(), sum[0], sum[1], stood[0], stood[1], sum[2], sum[5], sum[6], sum[3], sum[4], wait.as_millis(), sum[7], why[0], why[1], why[2], why[3], sum[8], sum[9], moved[0], moving[0], moved[1], moving[1]);
        println!("{map}: the search was on a processor for {:.0}% of the move, and the Neural Engine's own threads for {:.0}%", on * 100.0, nine[3] / think.as_secs_f64() * 100.0);
        if nine[0] > 0.0 { println!("{map}: the Neural Engine read {:.0} boards a move for the core's half in {:.0} runs, {:.0} ms of work", nine[1], nine[0], nine[2] * 1e3); }
    }
    if check { println!("{wrong} wrong"); }
    std::process::exit((wrong > 0) as i32);
}
