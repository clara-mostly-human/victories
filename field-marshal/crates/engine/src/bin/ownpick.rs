//! ownpick FROM TO OUT.own FILE.own ..: the lesson games with a number from FROM to before TO, out of all the files, into one; their lines into OUT.txt.
//! With HAVING=words only games whose line has those words.
use victris_engine::ownlog::Game;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (from, to): (u64, u64) = (a[0].parse().unwrap(), a[1].parse().unwrap());
    let (mut b, mut t, mut n) = (Vec::new(), String::new(), 0);
    let having = std::env::var("HAVING").unwrap_or_default();
    for f in &a[3..] {
        let lines = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap();
        let id = |l: &str| l.split(' ').next().and_then(|x| x.parse::<u64>().ok()).filter(|x| (from..to).contains(x) && l.contains(&having));
        let ids: Vec<u64> = lines.lines().filter_map(id).collect();
        for g in Game::read_all(&std::fs::read(f).unwrap()) { if ids.contains(&g.id) { g.write(&mut b); n += 1; } }
        for l in lines.lines() { if id(l).is_some() { t += l; t.push('\n'); } }
    }
    assert_eq!(n, t.lines().count(), "games and lines differ");
    std::fs::write(&a[2], b).unwrap();
    std::fs::write(a[2].replace(".own", ".txt"), t).unwrap();
    println!("{n} games");
}
