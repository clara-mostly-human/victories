//! The search in waves on the GPU of a Mac (`ocean`): its trees hold together, and they are the processor's (`wave::Slow`, which
//! `wave.rs` tests). Says so and passes where there is no such GPU.
#![cfg(target_os = "macos")]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::Engine;
use victris_gpusearch::flow::Lost;
use victris_gpusearch::ocean::Ocean;
use victris_gpusearch::tree::NONE;
use victris_gpusearch::wave::{Sea, Slow, Store, WAsk, WNode, WaveHow, Waves, ACT_STEP};
use victris_gpusearch::{GAims, Tables};

const MAPS: [&str; 3] = ["arena-21", "columns-21", "pillars-21"];

/// A position some way into a game.
fn start(e: &Engine, net: &PvNet, seed: u64) -> State {
    let mut rng = Rng::new(seed);
    loop {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(200) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(e, net, PvConfig::default());
            q.iterate(&s, 24);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { return s; }
    }
}
/// GPUSEARCH_NETS: another folder of networks, the big ones say
fn net(map: &str) -> PvNet {
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    PvNet::load(std::path::Path::new(&format!("{dir}/{map}.json"))).unwrap().widened()
}
fn open(nets: &[PvNet], engines: &[Engine], how: &WaveHow, exact: bool) -> Option<Ocean> {
    match Ocean::open_as(nets.iter().zip(engines).map(|(n, e)| (n, Tables::new(e, true).unwrap())).collect(), how, exact) {
        Ok(o) => Some(o),
        Err(why) => { assert!(!victris_gpusearch::gpu::there(), "{why}"); println!("nothing to check on this machine: {why}"); None }
    }
}

#[test]
fn the_tree_holds_together_through_a_game() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { width: 2048, several: 3, nodes: 300_000, grown: 150_000, acts: 1_500_000, ring: 1 << 18, known: 1 << 16, ..WaveHow::with_room(1) };
    let Some(sea) = open(&nets, &engines, &how, false) else { return };
    let mut w = Waves::new(sea, &how);
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        let mut rng = Rng::new(5);
        let cfg = PvConfig::default();
        let mut s = start(e, n, 11);
        w.plant(m, &s, &cfg).unwrap();
        w.adds_up().unwrap();
        let mut bad = 0;
        for t in 0..20 {
            let l = w.run(60_000, None, 2, None).unwrap();
            assert!(l == 60_000, "{map} {t}: {l} lines");
            assert!(w.quiet());
            w.adds_up().unwrap();
            let r = w.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let was = w.visits();
            assert_eq!(w.ponder(0, &pair[0], 20_000, None, 2).unwrap(), Some(20_000));
            assert!(w.quiet());
            w.adds_up().unwrap();
            assert_eq!(w.visits(), was + 20_000);
            bad += w.told().bad;
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            if !w.advance_to(e, &old, &s, &cfg) { w.plant(m, &s, &cfg).unwrap(); }
            w.adds_up().unwrap();
        }
        let t = w.told();
        println!("{map}: moved {} times, {} waves, {} positions, {} with lists, deepest {}, met {}, capped {}, stopped {}", w.moved.0, t.waves, t.nodes, t.grown, t.deep, t.met, t.capped, t.stopped);
        assert!(bad == 0);
    }
}

/// A turn in a position's list: its code, its share, the lines it had and what they brought.
type Turn = (u32, f32, u32, f32);
/// A position of a tree: how many turns from the root, its lines and what they brought, what the network says of it, and the two fighters' turns.
#[derive(Clone, PartialEq)]
struct Place { deep: u32, n: u32, w: f32, v: f32, turns: [Vec<Turn>; 2] }
/// A position's name: the turns that lead there from the root.
fn name_of(k: &Store, i: usize) -> u64 {
    let d = &k.nodes[i];
    if d.parent == NONE { 1 } else { name_after(k, name_of(k, d.parent as usize), d) }
}
fn name_after(k: &Store, before: u64, d: &WNode) -> u64 {
    let mix = |mut h: u64| { h = (h ^ h >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93); (h ^ h >> 29).wrapping_mul(0x9fb2_1c65_1e98_df25) ^ h >> 31 };
    let at = k.nodes[d.parent as usize].at;
    let [a, b] = [(at[0], d.pair >> 16), (at[1], d.pair & 0xffff)].map(|(l, i)| k.acts[l as usize * ACT_STEP + i as usize].code);
    mix(before ^ mix((a as u64) << 32 | b as u64 + 1))
}
fn lists(d: &WNode) -> [std::ops::Range<usize>; 2] { [0, 1].map(|x| { let at = d.at[x] as usize * ACT_STEP; at..at + (d.len >> (16 * x) & 0xffff) as usize }) }
fn places(k: &Store) -> HashMap<u64, Place> {
    let mut names: Vec<(u64, u32)> = vec![];
    k.nodes[..k.count.nodes as usize].iter().map(|d| {
        let (name, deep) = if d.parent == NONE { (1, 0) } else { let up = names[d.parent as usize]; (name_after(k, up.0, d), up.1 + 1) };
        names.push((name, deep));
        // (`at` is something else for as long as a position has no lists)
        let turns = lists(d).map(|l| if d.len == 0 { vec![] } else { k.acts[l].iter().map(|a| (a.code, a.prior, a.n, a.w)).collect() });
        (name, Place { deep, n: d.n, w: d.w, v: d.v, turns })
    }).collect()
}

/// The GPU, with all that its network ever said and its tree after each wave since these were last taken.
struct Heard<S>(S, HashMap<[u32; 2], Vec<f32>>, Vec<HashMap<u64, Place>>);
/// The processor beside it: after each wave its tree is held against the GPU's, up to the first wave after which they differ, and where they do.
/// `rounded`: how many sums were off by their rounding, and by how many of their last steps at most.
struct Beside<'a> { slow: Slow<'a>, gpu: Vec<HashMap<u64, Place>>, waves: usize, before: HashMap<u64, Place>, parted: Option<String>, rounded: (u32, f32) }
trait Says { fn says(&self) -> Vec<([u32; 2], Vec<f32>)>; }
impl Says for Ocean { fn says(&self) -> Vec<([u32; 2], Vec<f32>)> { self.said() } }
impl<S: Sea + Says> Sea for Heard<S> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.0.store() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn repack(&mut self) { self.0.repack() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) { self.0.go(ask, plant) }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let r = self.0.done(wait)?;
        if r {
            self.1.extend(self.0.says());
            self.2.push(places(&self.0.store()));
        }
        Ok(r)
    }
    fn back(&mut self) -> bool { self.0.back() }
}
impl Sea for Beside<'_> {
    fn turn_to(&mut self, map: usize) { self.slow.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.slow.store() }
    fn tables(&mut self) -> &mut Tables { self.slow.tables() }
    fn repack(&mut self) { self.slow.repack() }
    fn aims(&mut self) -> &mut GAims { self.slow.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) { self.slow.go(ask, plant) }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let r = self.slow.done(wait)?;
        if r && self.parted.is_none() {
            if let Some(gpu) = self.gpu.get(self.waves) { round_alike(&mut self.slow.store(), gpu, &mut self.rounded); }
            let (own, lines) = (places(&self.slow.store()), self.slow.store().nodes[0].n);
            match self.gpu.get(self.waves) {
                Some(gpu) if *gpu == own => {}
                gpu => self.parted = Some(format!("after wave {} ({lines} lines) {}", self.waves, gpu.map_or("the GPU has no such wave".into(), |g| difference(&self.before, g, &own)))),
            }
            self.waves += 1;
            self.before = own;
        }
        Ok(r)
    }
    fn back(&mut self) -> bool { self.slow.back() }
}
/// A sum of results counts in 4096ths. A number of 32 bits has them exactly up to 4096. A larger sum is rounded each time that something is added, so it hangs on the order
/// of the threads, which is another one each time on a GPU. Such a sum, and no other, may be some last steps off what it is on the processor. The processor's tree then goes
/// on with the GPU's.
/// A sum that comes to less may have been above 4096 while the wave was under way. A line counts as what its turn is worth so far on its way down, that is 1 at most, and is
/// put right once it is back, by 2 at most. So a sum is never further than 3 for each line of the wave from what it comes to, and from `ROUNDED` on it may have been there.
/// All below that must be the same to the last bit.
const ROUNDED: f32 = 4096.0 - 3.0 * WIDTH as f32;
/// The lines that a wave of this test begins with, at most.
const WIDTH: u32 = 1024;
fn round_alike(k: &mut Store, gpu: &HashMap<u64, Place>, rounded: &mut (u32, f32)) {
    let mut near = |own: &mut f32, gpu: f32| {
        // (the last step where it was rounded)
        let at = gpu.abs().max(4096.0);
        let last = f32::from_bits(at.to_bits() + 1) - at;
        if *own == gpu || gpu.abs() < ROUNDED || (*own - gpu).abs() > 16.0 * last { return; }
        *rounded = (rounded.0 + 1, rounded.1.max((*own - gpu).abs() / last));
        *own = gpu;
    };
    for i in 0..k.count.nodes as usize {
        let Some(g) = gpu.get(&name_of(k, i)) else { continue };
        near(&mut k.nodes[i].w, g.w);
        let d = k.nodes[i];
        if d.len == 0 { continue; }
        for (l, turns) in lists(&d).into_iter().zip(&g.turns) {
            for (a, b) in k.acts[l].iter_mut().zip(turns) { near(&mut a.w, b.3); }
        }
    }
}
/// The position nearest to the root that the two have otherwise. The lines of a wave come from there, so that is where it began.
fn difference(before: &HashMap<u64, Place>, gpu: &HashMap<u64, Place>, own: &HashMap<u64, Place>) -> String {
    let many = own.iter().filter(|(k, p)| gpu.get(k) != Some(p)).count() + gpu.keys().filter(|k| !own.contains_key(k)).count();
    // (a position's own lines are its parent's doing: the one whose turns got other lines with the same lines of its own comes first)
    let split = |k: &u64| match (gpu.get(k), own.get(k)) { (Some(g), Some(o)) => g.n == o.n, _ => false };
    let first = own.iter().filter(|(k, p)| gpu.get(k) != Some(p)).map(|(k, p)| (!split(k), p.deep, *k)).chain(gpu.iter().filter(|(k, _)| !own.contains_key(k)).map(|(k, p)| (true, p.deep, *k))).min();
    let Some((_, deep, k)) = first else { return "nothing differs".into() };
    let none = Place { deep, n: 0, w: 0.0, v: 0.0, turns: [vec![], vec![]] };
    let [was, g, o] = [before, gpu, own].map(|t| t.get(&k).unwrap_or(&none));
    let mut say = format!("{many} positions differ; the first is {deep} turns from the root, {} lines before the wave ({:?}); on the GPU {} lines ({:?}), worth {:?}; on the processor {} ({:?}), {:?}", was.n, was.w, g.n, g.w, g.v, o.n, o.w, o.v);
    for x in 0..2 {
        for i in 0..g.turns[x].len().max(o.turns[x].len()) {
            let [w, a, b] = [was, g, o].map(|p| p.turns[x].get(i).copied().unwrap_or((0, 0.0, 0, 0.0)));
            if a.2 != w.2 || b.2 != w.2 || a != b {
                say += &format!("\n    fighter {x}, turn {i} ({:x}, on the processor {:x}): share {:?} and {:?}, lines {} ({:?}); after it {} ({:?}) and {} ({:?})", a.0, b.0, a.1, b.1, w.2, w.3, a.2, a.3, b.2, b.3);
            }
        }
    }
    say
}

/// The GPU's tree is the processor's, line by line and to the last bit.
/// The two round exp, log, tanh and a sum of many otherwise, and where two turns are worth the same but for that, or the network's value of a position lies between
/// two 4096ths, they would take another one and the trees would part, with nothing wrong. So here both have the same numbers to go by: what the GPU's network said,
/// tanh worked out in the same steps (`worth_of`), and the shares as the GPU has them, which may be off this processor's by no more than such rounding. All that is
/// left are sums, products, quotients and square roots, and those are the same on both, but for the largest sums of results (`round_alike`). (Before that a parting was a "tie" when a change of the rule's constant by a few
/// last bits explained it. With the shares off by 4 last bits at most the processor's own trees parted without such a tie in 4 of 36 games, as early as after 513 lines.)
#[test]
fn it_is_the_processors_tree() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { both: false, width: WIDTH, ring: 1 << 18, ..WaveHow::with_room(200_000) };
    let Some(sea) = open(&nets, &engines, &how, true) else { return };
    let mut w = Waves::new(Heard(sea, HashMap::new(), vec![]), &how);
    let mut steps = vec![30u32];
    while steps.iter().sum::<u32>() < 20_000 { steps.push((steps.iter().sum::<u32>() / 8).max(32)); }
    let mut parted = 0;
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        for seed in 0..4 {
            let s = start(e, n, seed);
            let now = w.told().now;
            w.sea.2.clear();
            w.plant(m, &s, &PvConfig::default()).unwrap();
            // (all maps, because the boards' names go by the map's number too; and its inputs as the GPU lists them)
            let mut slow = Slow::new((0..3).map(|k| { let mut t = Tables::new(&engines[k], true).unwrap(); t.sums = true; (&nets[k], t) }).collect(), &how);
            // the GPU's tree as it was last, and of each list that was put right: what this processor had worked out
            let (last, own) = (Arc::new(Mutex::new(HashMap::<u64, Place>::new())), Arc::new(Mutex::new(HashMap::<(u64, usize), Vec<(u32, f32)>>::new())));
            slow.after = Some(Box::new({
                let (last, own, mut in_use) = (last.clone(), own.clone(), vec![]);
                move |k| {
                    let (last, mut own) = (last.lock().unwrap(), own.lock().unwrap());
                    in_use.resize(k.count.nodes as usize, false);
                    for i in 0..in_use.len() {
                        let d = k.nodes[i];
                        if in_use[i] || d.len == 0 { continue; }
                        let (name, at) = (name_of(&k, i), lists(&d));
                        in_use[i] = k.acts[at[0].clone()].iter().any(|a| a.n > 0);
                        let Some(g) = last.get(&name).filter(|_| !in_use[i]) else { continue };
                        for (x, l) in at.into_iter().enumerate() {
                            let (to, from) = (&mut k.acts[l], &g.turns[x]);
                            if to.len() != from.len() || to.iter().zip(from).all(|(a, b)| (a.code, a.prior) == (b.0, b.1)) { continue; }
                            own.insert((name, x), to.iter().map(|a| (a.code, a.prior)).collect());
                            for (a, b) in to.iter_mut().zip(from) { (a.code, a.prior) = (b.0, b.1); }
                        }
                    }
                }
            }));
            *last.lock().unwrap() = places(&w.sea.store());
            slow.told = Some(std::mem::take(&mut w.sea.1));
            let mut p = Waves::new(Beside { slow, gpu: vec![], waves: 0, before: HashMap::new(), parted: None, rounded: (0, 0.0) }, &how);
            // (how two fighters' lines are put together goes by the number of the wave)
            p.sea.store().count.now = now;
            p.plant(m, &s, &PvConfig::default()).unwrap();
            p.sea.before = places(&p.sea.store());
            p.sea.parted = (p.sea.before != *last.lock().unwrap()).then(|| "in the first position's lists".into());
            for l in &steps {
                if p.sea.parted.is_some() { break; }
                w.sea.2.clear();
                w.run(*l, None, 1, None).unwrap();
                w.adds_up().unwrap();
                p.sea.gpu = std::mem::take(&mut w.sea.2);
                p.sea.waves = 0;
                *last.lock().unwrap() = p.sea.gpu.last().unwrap().clone();
                p.sea.slow.told.as_mut().unwrap().extend(w.sea.1.drain());
                p.run(*l, None, 1, None).unwrap();
                assert!(p.sea.parted.is_some() || p.sea.waves == p.sea.gpu.len(), "{map}, start {seed}: another number of waves");
            }
            let own = own.lock().unwrap();
            let mut most = 0f32;
            for ((name, x), l) in own.iter() {
                let (mut a, mut b) = (l.clone(), last.lock().unwrap()[name].turns[*x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>());
                a.sort_by_key(|t| t.0);
                b.sort_by_key(|t| t.0);
                assert!(a.iter().zip(&b).all(|(a, b)| a.0 == b.0), "{map}, start {seed}: a list of other turns");
                most = a.iter().zip(&b).fold(most, |m, (a, b)| m.max((a.1 - b.1).abs() / b.1));
            }
            println!("{map}, start {seed}: {} lines, {} lists with shares off by up to {most:.1e} of them, {} large sums rounded otherwise by up to {:.1} last steps; {}", p.visits(), own.len(), p.sea.rounded.0, p.sea.rounded.1, p.sea.parted.as_deref().unwrap_or("the same tree"));
            assert!(most < 1e-5, "more than rounding");
            parted += p.sea.parted.is_some() as u32;
        }
    }
    assert!(parted == 0, "{parted} of 12 trees part");
}

/// The GPU moves the store together as the core does.
#[test]
fn it_moves_the_store_as_the_core_does() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { width: 4096, nodes: 400_000, grown: 200_000, acts: 1_600_000, ring: 1 << 18, known: 1 << 16, ..WaveHow::with_room(1) };
    let Some(sea) = open(&nets, &engines, &how, false) else { return };
    let mut w = Waves::new(sea, &how);
    let cfg = PvConfig::default();
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        let mut rng = Rng::new(9);
        let mut s = start(e, n, 21);
        w.plant(m, &s, &cfg).unwrap();
        for t in 0..6 {
            w.run(90_000, None, 2, None).unwrap();
            let r = w.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() || !w.advance_to(e, &old, &s, &cfg) { break; }
            // both from the same memory
            let root = w.at_root();
            let k = w.sea.store();
            let was = (*k.cfg, *k.count, k.nodes.to_vec(), k.pos.to_vec(), k.acts.to_vec(), k.kids.to_vec());
            w.sea.by_core = true;
            let there = w.gather_now();
            w.adds_up().unwrap();
            let core = (w.by_path(), all_of(&mut w), there);
            let k = w.sea.store();
            (*k.cfg, *k.count) = (was.0, was.1);
            k.nodes.copy_from_slice(&was.2);
            k.pos.copy_from_slice(&was.3);
            k.acts.copy_from_slice(&was.4);
            k.kids.copy_from_slice(&was.5);
            w.sea.by_core = false;
            w.set_root(root);
            let there = w.gather_now();
            w.adds_up().unwrap();
            let gpu = (w.by_path(), all_of(&mut w), there);
            println!("{map}, move {t}: {} of {} positions stay, root {root}", core.0.len(), was.1.nodes);
            assert!(core.0 == gpu.0 && core.1 == gpu.1 && core.2 == gpu.2, "{map}, move {t}: {} positions by the core, {} by the GPU", core.0.len(), gpu.0.len());
        }
    }
}
/// A search that gave up waiting while the GPU moved its store together plants no tree before that work is over: it would go over the new one.
#[test]
fn a_store_that_is_still_being_moved_spoils_no_new_tree() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { width: 4096, nodes: 400_000, grown: 200_000, acts: 1_600_000, ring: 1 << 18, known: 1 << 16, ..WaveHow::with_room(1) };
    let Some(sea) = open(&nets, &engines, &how, false) else { return };
    let mut w = Waves::new(sea, &how);
    let cfg = PvConfig::default();
    for round in 0..9 {
        let m = round % 3;
        let s = start(&engines[m], &nets[m], 40 + round as u64);
        w.plant(m, &s, &cfg).unwrap();
        w.run(90_000, None, 2, None).unwrap();
        w.sea.hasty(Some(0.0));
        assert!(!w.gather_now() && w.lost(), "round {round}: it did not give up");
        w.sea.hasty(None);
        let from = std::time::Instant::now();
        while !w.recover() { assert!(from.elapsed().as_secs_f64() < 5.0, "it does not come back"); }
        println!("round {round}: of use again after {:.1} ms", from.elapsed().as_secs_f64() * 1e3);
        w.plant(m, &s, &cfg).unwrap();
        for _ in 0..4 {
            w.run(10_000, None, 2, None).unwrap();
            w.adds_up().unwrap();
        }
    }
}
/// Every position's own numbers, its turns and what it is, whatever its place in the store.
fn all_of(w: &mut Waves<Ocean>) -> Vec<(u64, u64, u64, u64)> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let root = w.at_root() as usize;
    let k = w.sea.store();
    let hash = |f: &dyn Fn(&mut DefaultHasher)| { let mut h = DefaultHasher::new(); f(&mut h); h.finish() };
    let mut path = vec![0u64; k.count.nodes as usize];
    let mut all: Vec<_> = (0..k.count.nodes as usize).map(|i| {
        let d = k.nodes[i];
        if i != root { path[i] = hash(&|h| (path[d.parent as usize], d.pair).hash(h)); }
        let turns = hash(&|h| for x in 0..2 { for a in &k.acts[d.at[x] as usize * 8..][..(d.len >> (16 * x) & 0xffff) as usize] { (a.code, a.prior.to_bits(), a.n, a.w.to_bits()).hash(h); } });
        let p = &k.pos[d.grown as usize - 1];
        let bytes = unsafe { std::slice::from_raw_parts(p as *const _ as *const u8, std::mem::size_of_val(p)) };
        (path[i], hash(&|h| (d.n, d.w.to_bits(), d.v.to_bits(), d.len, d.pair, d.state, d.spare).hash(h)), turns, hash(&|h| bytes.hash(h)))
    }).collect();
    all.sort_unstable();
    all
}
