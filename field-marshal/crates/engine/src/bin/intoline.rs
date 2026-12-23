//! intoline NET MAP EVERY FILE.own ..: turns of lesson games in which a side sees a shot that would miss it where it stands but that some of its steps or dashes would run into, too late to get out
//! again (`pvsearch::ways_past`): how much of the network's shares, and of its search's recorded shares, go to those steps and dashes, from the side's own view.
use victris_engine::ownlog::{Game, SEEN, UNSEEN};
use victris_engine::pvnet::{PvNet, ATTACKS, CLASSES};
use victris_engine::pvsearch::{feet, ways_out, ways_past, PvConfig, Search};
use victris_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap().widened();
    net.one_ages();
    let every: usize = a[2].parse().unwrap();
    let (mut n, mut games) = (0usize, 0);
    let mut sums: Vec<[f64; 5]> = vec![[0.0; 5]; 2];
    let mut sq = [[0.0f64; 2]; 2];
    for f in &a[3..] {
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            games += 1;
            g.with_since(&e);
            for r in g.recs.iter().filter(|r| r.kind == SEEN || r.kind == UNSEEN) {
                let me = r.me as usize;
                if ways_out(&e, &r.s, me).is_some() { continue }
                let Some(out) = ways_past(&e, &r.s, me, true) else { continue };
                n += 1;
                if n % every != 0 { continue }
                let k = (r.kind == UNSEEN) as usize;
                let all: f64 = r.pol.iter().map(|p| *p as f64).sum::<f64>().max(1.0);
                let search = (0..CLASSES).filter(|c| !out[c / ATTACKS]).map(|c| r.pol[c] as f64).sum::<f64>() / all;
                let top = (0..CLASSES).max_by_key(|c| r.pol[*c]).unwrap();
                let mut s = Search::new(&e, &net, PvConfig { even: 0.0, even_root: 0.0, corner: [2; 2], reach: true, whole: true, ..Default::default() });
                s.iterate(&r.s, 0);
                let own: f64 = s.root_shares()[me].iter().filter(|t| !out[feet(&t.0)]).map(|t| t.1 as f64).sum();
                let v = &mut sums[k];
                v[0] += 1.0; v[1] += own; v[2] += search; v[3] += !out[top / ATTACKS] as u8 as f64; v[4] += out.iter().filter(|x| !**x).count() as f64;
                sq[k][0] += own * own; sq[k][1] += search * search;
            }
        }
    }
    for (k, name) in ["in sight", "out of sight"].iter().enumerate() {
        let v = sums[k];
        let c = v[0].max(1.0);
        let e = |i: usize| { let m = v[1 + i] / c; 196.0 * ((sq[k][i] / c - m * m) / c).max(0.0).sqrt() };
        println!("{name}: {} such turns ({:.1} a game), {:.1} of 17 ways lead into the line; shares on them: network {:.2}% +-{:.2}, its search {:.2}% +-{:.2}; first choice of the search {:.2}%",
            v[0], v[0] * every as f64 / games as f64, v[4] / c, 100.0 * v[1] / c, e(0), 100.0 * v[2] / c, e(1), 100.0 * v[3] / c);
    }
}
