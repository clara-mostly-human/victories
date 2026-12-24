#[cfg(target_os = "macos")]
fn main() {
    use victris_engine::{pvnet::PvNet, pvsearch::PvConfig, Engine};
    use victris_gpusearch::{game::game, ocean::*, wave::*, Tables};
    std::env::set_var("GPUSEARCH_LOOK", "1");
    let e = Engine::shipped("arena-21");
    let net = PvNet::load(std::path::Path::new("models/pv/arena-21.json")).unwrap().widened();
    let how = WaveHow { width: 4096, ..WaveHow::with_room(400_000) };
    let cfg = PvConfig::default();
    let g = game(&e, &net, cfg, 6);
    let mut w = Waves::new(Ocean::open(vec![(&net, Tables::new(&e, true).unwrap())], &how).unwrap(), &how);
    let own = LOOK_AT.load(std::sync::atomic::Ordering::SeqCst) as *const u32;
    let items = 4 * WMAX;
    let (mut bad, mut all) = (0, 0);
    for (s, _) in &g {
        w.plant(0, s, &cfg).unwrap();
        for _ in 0..150 {
            let was = w.told();
            let width = if all % 3 == 2 { 1 + all % 7 } else { 4096 }; w.sea.go(&WAsk::new(0, width as u32), false); assert!(w.sea.done(f64::MAX).is_ok());
            let t = w.told();
            all += 1;
            let n = unsafe { std::ptr::read_volatile(&w.told().items) } as usize;
            let sums = unsafe { std::slice::from_raw_parts(own.add(items * 8), items * 4) };
            let it = unsafe { std::slice::from_raw_parts(own, items * 8) };
            let wrong: Vec<usize> = (0..n).filter(|k| sums[k * 4 + 2] != 0).collect();
            if !wrong.is_empty() || w.adds_up().is_err() {
                bad += 1;
                println!("wave {}: {} lines more, wide {}, lines_now {}, items {n}, head {} tail {} busy {}; {:?}", t.waves, t.lines - was.lines, t.wide, t.lines_now, t.head, t.tail, t.busy, w.adds_up());
                for &k in wrong.iter().take(6) {
                    let kids: Vec<usize> = (0..n).filter(|j| it[j * 8 + 4] == k as u32).collect();
                    println!("   item {k}: left {} n {} q {} node {} up {}; {} items under it", sums[k * 4 + 2] as i32, sums[k * 4], it[k * 8 + 1], it[k * 8], it[k * 8 + 4] as i32, kids.len());
                }
                break;
            }
        }
        if bad > 5 { break; }
    }
    println!("{bad} bad of {all}");
}
#[cfg(not(target_os = "macos"))]
fn main() {}
