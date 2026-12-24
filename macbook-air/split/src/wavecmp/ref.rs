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
fn go(q: &mut Search, _net: &PvNet, s: &victris_engine::State, lines: u32, width: usize, cap: f32) -> u32 {
    if std::env::var_os("PLAIN").is_some() { q.iterate(s, lines); return lines; }
    q.iterate_waves(s, lines, victris_engine::pvsearch::Waves { width, cap, by_pair: true, mix: false, count: false }).lines
}
