//! story DIR LIST NET [--tries 8] [--ticks 12] [--deep 4]: reads out what the three layers and today's network search make of two moves of a real turn. LIST: name TAB
//! replay TAB tick TAB seat TAB move TAB move, a move as "GO" or "GO+ATTACK" (as `threelayers` names them). For each of the two: what the layers say, the line they fear (after the
//! move the other's reply that is worst for us by them, our best way, and so on for `deep` ticks), and how it went in each try with the network's search playing both.

use victris_engine::events::Event;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::state::State;
use victris_engine::tactics::{attack_of, played};
use victris_engine::{Engine, RawTurn};
use victris_exact::{go_of, layers::Layers};

struct Story<'a> {
    l: &'a Layers,
    net: &'a PvNet,
}

impl Story<'_> {
    fn name(&self, t: &RawTurn) -> String {
        go_name(go_of(t)).to_string() + &attack_of(t).map_or(String::new(), |a| format!("+{}", self.l.e.rules.attacks[a].name))
    }

    /// Plays a turn; what hit whom and what else came of it, in words.
    fn step(&self, s: &mut State, x: usize, turns: &[RawTurn; 2]) -> (i32, String) {
        let was = s.fighters.map(|f| f.hp);
        let mut events = Vec::new();
        self.l.e.step_events(s, turns, &mut events);
        let who = |i: u8| if i as usize == x + 1 { "we" } else { "they" };
        let said: Vec<String> = events.iter().filter_map(|v| Some(match v {
            Event::Hit { target, attack, damage, .. } => format!("{} -{damage} {}", who(*target), self.l.e.rules.attacks[*attack as usize].name),
            Event::WallSlam { target, damage, .. } => format!("{} -{damage} WALL", who(*target)),
            Event::ZoneDamage { fighter, damage } => format!("{} -{damage} zone", who(*fighter)),
            Event::Collision { fighters, damage, .. } => format!("{} -{damage} bump", who(fighters[0])),
            Event::Pickup { fighter, kind, .. } => format!("{} take {kind:?}", who(*fighter)),
            _ => return None,
        })).collect();
        let lost = [0, 1].map(|i| was[i] - s.fighters[i].hp);
        (lost[1 - x] - lost[x], said.join(", "))
    }

    /// What we make of a position: our best way's worth, and the way.
    fn best(&self, s: &State, x: usize) -> Option<(f32, f32, f32, RawTurn)> {
        let f = self.l.turn(s, x, 0.06, 1)?;
        let w = &f.found.list[0];
        Some((w.ours - w.theirs, w.ours, w.theirs, f.turn))
    }

    fn board(&self, s: &State, x: usize) {
        let (e, m) = (self.l.e, &self.l.e.map);
        let [a, b] = [x, 1 - x].map(|i| s.fighters[i].pos);
        let (lo, hi) = ([0, 1].map(|k| (a[k].min(b[k]) - 5).max(0)), [(a[0].max(b[0]) + 5).min(m.w - 1), (a[1].max(b[1]) + 5).min(m.h - 1)]);
        for y in lo[1]..=hi[1] {
            let row: String = (lo[0]..=hi[0]).map(|c| {
                let p = [c, y];
                let pad = m.pads.iter().position(|q| q.pos == p);
                if p == a { 'U' } else if p == b { 'T' } else if s.projectiles().iter().any(|q| q.pos == p) { '*' } else if s.areas().iter().any(|q| q.pos == p) { 'F' }
                else if m.is_wall(p) { '#' } else if let Some(k) = pad { if victris_engine::movemap::facts::Facts::pad_clock(s, k) == 0 { 'P' } else { 'p' } } else { '.' }
            }).collect();
            println!("    {y:>2} {row}");
        }
        for (i, who) in [(x, "U we  "), (1 - x, "T they")] {
            let f = &s.fighters[i];
            let w: Vec<String> = e.rules.attacks.iter().zip(&f.cd_attack).map(|(a, cd)| format!("{} {cd}", a.name)).collect();
            println!("  {who} {:?} hp {} step {} dash {} {}{}{}", f.pos, f.hp, f.cd_move, f.cd_dash, w.join(" "), if f.power_until >= s.tick { format!(" POWER {}", f.power_until - s.tick + 1) } else { String::new() }, if f.state_end > s.tick { " STUNNED" } else { "" });
        }
        s.projectiles().iter().for_each(|p| println!("  shot of {} at {:?} to {:?}", if p.owner as usize == x { "ours" } else { "theirs" }, p.pos, p.target));
        s.areas().iter().for_each(|a| println!("  frost {a:?}"));
        println!("  pads {}", m.pads.iter().enumerate().map(|(k, p)| format!("{:?}{:?} {}", p.kind, p.pos, victris_engine::movemap::facts::Facts::pad_clock(s, k))).collect::<Vec<_>>().join(" "));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (tries, ticks, deep) = (number("--tries", 8), number("--ticks", 12), number("--deep", 4));
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", 3).unwrap();
    let net = PvNet::load(std::path::Path::new(&args[2])).expect("cannot read the network");
    let t = Story { l: &l, net: &net };
    for line in std::fs::read_to_string(&args[1]).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        println!("=== {line}");
        t.board(&s, x);
        let Some(p) = l.turn(&s, x, 0.3, 1) else { continue };
        println!("  mode {:?}; they usually: {}", p.found.mode, { let mut r = p.found.replies.clone(); r.sort_by(|a, b| b.1.total_cmp(&a.1)); r.iter().take(6).map(|r| format!("{} {:.0}%", go_name(r.0), 100.0 * r.1)).collect::<Vec<_>>().join(", ") });
        let mut search = Search::new(l.e, &net, PvConfig { lead_at: 256, ..Default::default() });
        search.iterate(&s, 1600);
        let theirs: Vec<(RawTurn, u32)> = search.root()[1 - x].iter().map(|v| (v.0, v.1)).collect();
        for name in &f[4..6] {
            let Some(w) = p.found.list.iter().find(|w| t.name(&played(&l.o, l.e, &s, x, w, &p.found.replies)) == *name) else { println!("  {name}: not offered"); continue };
            let first = played(&l.o, l.e, &s, x, w, &p.found.replies);
            println!("  -- {name}: total {:+.1}: we get {:.1}, they get {:.1}, exact gives up {:.1}, nudge {:+.1}", w.total(), w.ours, w.theirs, w.gives.map_or(f32::NAN, |g| g.0), w.nudge);
            // the line we fear: the reply after which we stand worst by our own reckoning
            let (mut n, mut ours, mut sum, mut line) = (s, first, 0, Vec::new());
            for _ in 0..deep {
                let mut worst: Option<(f32, State, String, i32, RawTurn)> = None;
                let mut replies: Vec<RawTurn> = Vec::new();
                if let Some(q) = l.turn(&n, 1 - x, 0.03, 1) {
                    for w in q.found.list.iter() {
                        if q.found.list.iter().take_while(|v| !std::ptr::eq(*v, w)).filter(|v| v.go == w.go).count() < 2 && replies.len() < 24 {
                            replies.push(played(&l.o, l.e, &n, 1 - x, w, &q.found.replies));
                        }
                    }
                }
                for reply in replies {
                    let mut m = n;
                    let (hp, said) = t.step(&mut m, x, &if x == 0 { [ours, reply] } else { [reply, ours] });
                    let worth = hp as f32 + t.l.ahead(&m, x, 1).0.map_or(0.0, |f| f.list.iter().map(|w| w.ours - w.theirs).fold(f32::MIN, f32::max));
                    if worst.as_ref().is_none_or(|w| worth < w.0) {
                        worst = Some((worth, m, said, hp, reply));
                    }
                }
                let Some((worth, m, said, hp, reply)) = worst else { break };
                sum += hp;
                line.push(format!("{} v {}: {}[{sum:+} so far, then {:+.0}]", t.name(&ours), t.name(&reply), if said.is_empty() { String::new() } else { said + " " }, worth - hp as f32));
                n = m;
                let Some(b) = t.best(&n, x) else { break };
                ours = b.3;
            }
            println!("     feared: {}", line.join("; "));
            let seed = tick as u64 * 7919 + x as u64 + r.seed as u64 * 104_729;
            for k in 0..tries {
                let mut rng = Rng::new(seed.wrapping_mul(1_000_003).wrapping_add(k as u64));
                let other = pick(&theirs, 1.0, &mut rng);
                let mut turns = if x == 0 { [first, other] } else { [other, first] };
                let (mut n, mut sum, mut line) = (s, 0, Vec::new());
                for i in 0..ticks {
                    let (hp, said) = t.step(&mut n, x, &turns);
                    sum += hp;
                    if i < 3 || !said.is_empty() {
                        line.push(format!("{}:{} v {}{}", i + 1, t.name(&turns[x]), t.name(&turns[1 - x]), if said.is_empty() { String::new() } else { format!(" ({said})") }));
                    }
                    if n.result.is_some() {
                        break;
                    }
                    let mut search = Search::new(l.e, t.net, PvConfig::default());
                    search.iterate(&n, 400);
                    turns = search.root().map(|v| pick(&v.iter().map(|v| (v.0, v.1)).collect::<Vec<_>>(), 1.0, &mut rng));
                }
                println!("     try {k} {sum:+}: {}", line.join(" | "));
            }
        }
    }
}
