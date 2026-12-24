//! Waves in today's search against the waves they were tested with: prints the visits at the root over some positions.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let (lines, width, cap) = (a[2].parse::<u32>().unwrap(), a[3].parse::<usize>().unwrap(), a[4].parse::<f32>().unwrap());
    for g in 0..8u64 {
        let mut rng = Rng::new(900 + g);
        let mut s = e.new_match(300 + g as i64);
        for _ in 0..20 + 12 * g {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut m = s;
            e.step(&mut m, &pair);
            if m.result.is_some() { break; }
            s = m;
        }
        let mut q = Search::new(&e, &net, PvConfig::default());
        let n = go(&mut q, &net, &s, lines, width, cap);
        let r = q.root();
        println!("{g} lines {n} nodes {} {}", q.nodes(), r.iter().map(|x| x.iter().map(|t| t.1.to_string()).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(" "));
    }
}
type Cell<T> = std::cell::UnsafeCell<T>;
struct OnCpu<'a> { net: &'a PvNet, room: usize, x: Vec<Cell<Vec<victris_engine::pvnet::Inputs>>>, o: Vec<Cell<Vec<[f32; 1 + victris_engine::pvnet::CLASSES]>>> }
unsafe impl Sync for OnCpu<'_> {}
impl<'a> OnCpu<'a> {
    fn new(net: &'a PvNet, slots: usize, room: usize) -> OnCpu<'a> {
        OnCpu { net, room, x: (0..slots).map(|_| Cell::new((0..2 * room).map(|_| victris_engine::pvnet::Inputs::default()).collect())).collect(), o: (0..slots).map(|_| Cell::new(vec![[0.0; 1 + victris_engine::pvnet::CLASSES]; 2 * room])).collect() }
    }
}
impl victris_engine::pvsearch::Reader for OnCpu<'_> {
    fn slots(&self) -> usize { self.x.len() }
    fn room(&self) -> usize { self.room }
    fn put(&self, k: usize, v: usize, x: &victris_engine::pvnet::Inputs) {
        let to = unsafe { &mut (&mut *self.x[k].get())[v] };
        (to.n, to.n0, to.n1) = (x.n, x.n0, x.n1);
        to.idx[..x.n].copy_from_slice(&x.idx[..x.n]);
        to.val[..x.n].copy_from_slice(&x.val[..x.n]);
    }
    fn go(&self, k: usize, views: usize) {
        let mut p = victris_engine::pvnet::Pass::default();
        let (x, o) = unsafe { (&*self.x[k].get(), &mut *self.o[k].get()) };
        for v in 0..views {
            self.net.forward(&x[v], &mut p);
            o[v][0] = p.g;
            o[v][1..].copy_from_slice(&p.logits);
        }
    }
    fn done(&self, _: usize) -> bool { true }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + victris_engine::pvnet::CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}

fn go(q: &mut Search, net: &PvNet, s: &victris_engine::State, lines: u32, width: usize, cap: f32) -> u32 {
    if std::env::var_os("PLAIN").is_some() { q.iterate(s, lines); return lines; }
    let r = OnCpu::new(net, 8, 256);
    let waves = std::env::args().nth(6).map_or(1, |v| v.parse().unwrap());
    q.iterate_batched(s, lines, 1, None, &r, victris_engine::pvsearch::Batching { flight: width, least: (width / 4).max(1), loss: 0.0, by_pair: true, cap, waves, ..Default::default() }).lines
}
