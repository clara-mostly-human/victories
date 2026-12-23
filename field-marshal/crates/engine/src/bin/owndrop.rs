//! owndrop FILE.own...: takes out of lesson files the games whose line (FILE.txt) says that one side alone played no drawn turns (program 17:
//! "steady 0" or "steady 1" in a file that has "steady -" too), and those of programs 15 to 19 (their lines count "theirs-same") in which the
//! solved positions took the place of the search's turn more than MANY times: a turn that is level in hp for 7 ticks was played there in place
//! of a shot, or a side stood still. The lines stay.
use std::collections::HashSet;
use victris_engine::ownlog::Game;

const MANY: u32 = 5;

fn main() {
    let (mut kept, mut gone) = (0, 0);
    for f in std::env::args().skip(1) {
        let t = std::fs::read_to_string(std::path::Path::new(&f).with_extension("txt")).unwrap_or_default();
        let alone = t.contains(" steady -");
        let many = |l: &str| l.contains(" theirs-same ") && l.split(" as-solved ").nth(1).and_then(|r| r.split(' ').next()?.parse::<u32>().ok()).is_some_and(|n| n > MANY);
        let out: HashSet<u64> = t.lines().filter(|l| alone && (l.contains(" steady 0") || l.contains(" steady 1")) || many(l)).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        let g = Game::read_all(&std::fs::read(&f).unwrap());
        let n = g.len();
        let mut b = Vec::new();
        g.iter().filter(|g| !out.contains(&g.id)).for_each(|g| { g.write(&mut b); kept += 1; });
        if out.is_empty() { continue; }
        gone += n - g.iter().filter(|g| !out.contains(&g.id)).count();
        std::fs::write(format!("{f}.part"), &b).unwrap();
        std::fs::rename(format!("{f}.part"), &f).unwrap();
    }
    println!("{kept} games kept, {gone} taken out");
}
