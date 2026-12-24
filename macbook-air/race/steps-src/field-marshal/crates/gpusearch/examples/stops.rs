// THROWAWAY: lines thrown away with and without groups, and what that does to the root, against one line after the other.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::*;
use victris_gpusearch::game::game;
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::{GAims, GPos, Tables};
struct Late<'a>(Slow<'a>);
impl Chip for Late<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.0.tree() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn good(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) { self.0.start(slot, n) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { if wait > 0.0 { self.0.done(slot, wait) } else { Ok(false) } }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, lines, from, to): (_, u32, usize, usize) = (&a[1], 1000 * a[2].parse::<u32>().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).unwrap().widened();
    let e = Engine::shipped(map);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let small = PvNet::load(std::path::Path::new(&format!("/home/user/w/cg/small/{map}.json"))).unwrap().widened();
    let played = game(&e, &small, cfg, 200);
    // waiting, batch, together, heavy, lines
    let ways: Vec<Vec<u32>> = a[5..].iter().map(|w| w.split(',').map(|v| v.parse().unwrap()).collect()).collect();
    for i in from..to {
        let s = &played[(i * 37 + 11) % played.len()].0;
        for w in &ways {
            let n = (lines as f64 * w[4] as f64 / 100.0) as u32;
            let how = FlowHow { most: w[0], kids: 0, together: w[2], heavy: w[3], walkers: if w[0] == 1 { 1 } else { 6 }, ..FlowHow::with_room(2 * n + 4096) };
            let mut f = Flow::new(Late(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, w[1] as usize, 3)), &how);
            f.plant(0, s, &cfg).unwrap();
            let t0 = std::time::Instant::now();
            f.run(n / 3, None, 2, None).unwrap();
            let was = f.told().0;
            f.run(n - n / 3, None, 2, None).unwrap();
            let t = f.told().0;
            let r = f.root();
            let all = [0, 1].map(|x| { let mut v: Vec<(u32, u32, f32)> = r[x].iter().filter(|a| a.1 > 0).map(|a| (a.0.pack().unwrap(), a.1, a.2)).collect(); v.sort_by_key(|v| std::cmp::Reverse(v.1)); v });
            let l = (t.lines - was.lines) as f64;
            println!("{i} {} v {:.4} thrown {:.3} stops {:.3} asked {:.3} t {:.1} | {} | {}", a[5..][ways.iter().position(|x| x == w).unwrap()], f.value(), (t.walks - was.walks) as f64 / l - 1.0, (t.stopped - was.stopped) as f64 / l, (t.asked - was.asked) as f64 / l, t0.elapsed().as_secs_f64(),
                all[0].iter().map(|v| format!("{},{}", v.0, v.1)).collect::<Vec<_>>().join(" "), all[1].iter().map(|v| format!("{},{}", v.0, v.1)).collect::<Vec<_>>().join(" "));
        }
    }
}
