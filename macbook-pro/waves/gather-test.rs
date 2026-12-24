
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
            let (k, root) = (w.sea.store(), w.at_root());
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
