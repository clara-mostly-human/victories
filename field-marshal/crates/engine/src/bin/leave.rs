//! What a position in real games led to, for pricing what a move leaves behind.
//!
//! leave LIST DIR OUT [--every 4] [--net NET.json] [--setups FILE]
//!
//! LIST has one game a line: id, a number, the names of fighter 0 and 1 with a | between. Writes rows of
//! [`WIDTH`] f32 to OUT.turns (every Nth turn with the other in sight, both seats) and to OUT.sure (every
//! turn in which a wall push would land whatever the other does with its feet), and the names to OUT.names.
//! Columns: `COLUMNS`. `value` is the network's, -1 to 1, `gain` and `ogain` what the best setup that is on wins
//! us and them, `caught` what the move played costs in wall pushes to come (`StayOut::price`) and `cleared`
//! what the cheapest move would have; `gave` is what the move played gives up in setups (`searcher::setup_costs`)
//! and `spread` the most a move does, `push_cost`, `shot_cost` and `air_cost` what the move played costs in the
//! map's dangers (`costs`) more than the move that costs least there, `raw` and `oraw` the two setups' hp before
//! what they spend is taken off, `plays` 1 where the move played is the setup's; all 0 without the two files.
//! With `--reach N` what the move played leads to in setups within N ticks (`reach`), ours and theirs, for exact play and
//! with every reply as likely (`_mean`), and the best any move does.
//! With `--pads` the turns out of sight are in it too, and for the first two power and health pads how many turns are
//! `left` until something is on it (-1: far off, or outside the zone) and who can make `sure` of it (1 us, -1 them). A lead is our hp less theirs; `d10` is the lead 10 turns on (or at the end) less now's.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::costs::{Costs, Prices};
use victris_engine::geom::chebyshev;
use victris_engine::movemap::{wait_of, MoveMap, GOS};
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::{setup_costs, Pushes, Spot};
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::{Facts, Stand};
use victris_engine::reach::{ways, Way};
use victris_engine::setupbook::Book;
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::stayout::{go_of, StayOut};
use victris_engine::turn::AttackIn;
use victris_engine::Engine;

const COLUMNS: &str = "game seat tick me them hp ohp step dash gun push frost ostep odash ogun opush ofrost power opower dist out oout \
shots oshots areas oareas go attack d1 d3 d5 d10 d20 d40 result left sees sure_step sure_dash slammed ogo oattack value gain ogain caught cleared gave spread push_cost shot_cost air_cost raw oraw plays p1left p1sure p2left p2sure h1left h1sure h2left h2sure go_ours go_ours_mean best_ours go_theirs go_theirs_mean best_theirs best_ours_mean best_theirs_mean";
const WIDTH: usize = 71;

fn main() {
    assert_eq!(COLUMNS.split_whitespace().count(), WIDTH);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (list, dir, out) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1], &args[2]);
    let every: usize = args.iter().position(|a| a == "--every").map_or(4, |i| args[i + 1].parse().unwrap());
    let e = Engine::shipped("columns-21");
    let m = MoveMap::new(&e, |_| true);
    let p = Pushes::new(&e, &m, 1);
    let opt = |n: &str| args.iter().position(|a| a == n).map(|i| &args[i + 1]);
    let net = opt("--net").map(|p| PvNet::load(std::path::Path::new(p)).expect("a network"));
    let book = opt("--setups").map(|p| {
        let (b, refused) = Book::read(&e, &std::fs::read_to_string(p).expect("the setups"));
        eprintln!("{} setups, {} lines not used {:?}", b.lines, refused.len(), refused.first());
        b
    });
    let races = args.iter().any(|a| a == "--pads").then(|| Facts::of(&e));
    let reach = args.iter().position(|a| a == "--reach").map(|i| (args[i + 1].parse::<usize>().unwrap(), MoveMap::new(&e, |_| true)));
    let dangers = net.as_ref().and_then(|_| Prices::of(&e));
    let stay = net.as_ref().and_then(|_| StayOut::of(&e));
    let games: Vec<&str> = list.lines().collect();
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut listed = String::new();
    for n in games.iter().flat_map(|l| l.split('\t').nth(2).unwrap().split('|')) {
        let next = names.len();
        names.entry(n).or_insert_with(|| {
            listed += &format!("{n}\n");
            next
        });
    }
    std::fs::write(format!("{out}.names"), listed).unwrap();
    std::fs::write(format!("{out}.columns"), COLUMNS).unwrap();
    let file = |end: &str| Mutex::new(std::io::BufWriter::new(std::fs::File::create(format!("{out}.{end}")).unwrap()));
    let (turns, sure) = (file("turns"), file("sure"));
    let (next, odd) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let g = next.fetch_add(1, Relaxed);
                let Some(line) = games.get(g) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let who: Vec<usize> = f[2].split('|').map(|n| names[n]).collect();
                let Some(r) = std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.map.w == e.map.w && r.engine.rules.hash == e.rules.hash) else {
                    odd.fetch_add(1, Relaxed);
                    continue;
                };
                let e = &r.engine;
                let mut s = e.new_match(r.seed);
                let mut states: Vec<State> = vec![s];
                let mut slams = Vec::new();
                for t in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    slams.push(e.step(&mut s, &t.turns).slammed);
                    states.push(s);
                }
                let n = slams.len();
                let result = s.result.as_ref().and_then(|w| w.winner);
                let named = |n: &str| e.rules.attacks.iter().position(|a| a.name == n).unwrap();
                let (gun, frost) = (named("ranged"), named("frostburst"));
                let burst = e.rules.attacks.iter().position(|a| a.is_burst()).unwrap();
                let (mut a, mut b): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
                for k in 0..n {
                    let s = &states[k];
                    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                    if !sees && races.is_none() {
                        continue;
                    }
                    let mut pads = [-1.0f32, 0.0, -1.0, 0.0, -1.0, 0.0, -1.0, 0.0];
                    for (i, kind) in [PadKind::Power, PadKind::Health].into_iter().enumerate() {
                        let of_kind = (0..e.map.pads.len()).filter(|p| e.map.pads[*p].kind == kind);
                        for (nth, pad) in of_kind.enumerate() {
                            let Some(stand) = races.and_then(|r| r.pad(s, 0, pad)) else { continue };
                            let at = 4 * i + 2 * nth.min(1);
                            pads[at] = Facts::pad_clock(s, pad) as f32;
                            pads[at + 1] = match stand {
                                Stand::Sure => 1.0,
                                Stand::Open => 0.0,
                                Stand::Lost => -1.0,
                            };
                        }
                    }
                    let w = [0, 1].map(|i| m.waits.iter().position(|w| *w == wait_of(s, i)));
                    let mut value = None;
                    for x in 0..2 {
                        let o = 1 - x;
                        let (me, them) = (&s.fighters[x], &s.fighters[o]);
                        // a wall push that lands now, by what our feet have to do for it
                        let (mut by_step, mut by_dash) = (false, false);
                        if let (Some(wx), Some(wo), 0) = (w[x], w[o], me.cd_attack[burst]) {
                            let spot = Spot { tiles: [m.tile_at(me.pos), m.tile_at(them.pos)], waits: [wx, wo] };
                            for way in p.ways(&m, spot, 0).iter().filter(|w| w.escapes == 0) {
                                *if way.go > 8 { &mut by_dash } else { &mut by_step } = true;
                            }
                        }
                        let on = (k + g) % every == 0;
                        if !on && !by_step && !by_dash {
                            continue;
                        }
                        let v0 = net.as_ref().map_or(0.0, |n| *value.get_or_insert_with(|| n.eval(e, s).v0)) * if x == 0 { 1.0 } else { -1.0 };
                        let on_now = [0, 1].map(|i| book.as_ref().and_then(|b| b.on(s, i)));
                        let gain = |i: usize| on_now[i].map_or(0.0, |t| t.entry.net);
                        let raw = |i: usize| on_now[i].map_or(0.0, |t| t.entry.gain);
                        let played = &r.ticks[k].turns[x];
                        let plays = book.as_ref().zip(on_now[x]).is_some_and(|(b, t)| {
                            b.turns(&t).iter().any(|(_, t)| (t.mv, t.dash, t.attack) == (played.mv, played.dash, played.attack))
                        });
                        let costs = book.as_ref().map_or([0.0; GOS], |b| setup_costs(e, b, s, x));
                        let danger = dangers.map_or(Costs::default(), |p| p.costs(e, s, x));
                        let price = stay.map_or([0.0; GOS], |o| o.price(s, x));
                        let may = stay.and_then(|o| o.may(s, x)).unwrap_or(0);
                        let cheapest = (0..GOS).filter(|g| may >> g & 1 != 0).map(|g| price[g]).fold(f32::MAX, f32::min);
                        let more = |c: &[f32; GOS]| {
                            let least = (0..GOS).filter(|g| may >> g & 1 != 0).map(|g| c[g]).fold(f32::MAX, f32::min);
                            if may == 0 { 0.0 } else { c[go_of(&r.ticks[k].turns[x])] - least }
                        };
                        let lead = |k: usize| (states[k.min(n)].fighters[x].hp - states[k.min(n)].fighters[o].hp) as f32;
                        let out = |f: &victris_engine::state::Fighter| if f.state == FState::Idle { 0 } else { f.state_end - s.tick + 1 };
                        let power = |f: &victris_engine::state::Fighter| if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick).max(0) };
                        let shots = |i: usize| s.projectiles[..s.n_projectiles as usize].iter().filter(|p| p.owner as usize == i).count();
                        let areas = |i: usize| s.areas[..s.n_areas as usize].iter().filter(|p| p.owner as usize == i).count();
                        let turn = |i: usize| {
                            let t = &r.ticks[k].turns[i];
                            (go_of(t) as f32, if let AttackIn::Named { attack, .. } = t.attack { attack as f32 } else { -1.0 })
                        };
                        let side = if x == 0 { 1.0 } else { -1.0 };
                        let w = reach.as_ref().zip(book.as_ref()).and_then(|((n, m), b)| ways(m, b, e, s, x, *n));
                        let ways = w.map_or([0.0; 8], |w| {
                            let all = |l: &[Option<Way>; GOS], f: fn(&Way) -> f32, up: bool| l.iter().flatten().map(f).reduce(|a, b| if up { a.max(b) } else { a.min(b) }).unwrap_or(0.0);
                            let (o, t) = (w.ours[go_of(played)].unwrap_or_default(), w.theirs[go_of(played)].unwrap_or_default());
                            [o.hp, o.mean, all(&w.ours, |w| w.hp, true), t.hp, t.mean, all(&w.theirs, |w| w.hp, false), all(&w.ours, |w| w.mean, true), all(&w.theirs, |w| w.mean, false)]
                        });
                        let row: [f32; WIDTH] = [
                            g as f32, x as f32, k as f32, who[x] as f32, who[o] as f32, me.hp as f32, them.hp as f32,
                            me.cd_move as f32, me.cd_dash as f32, me.cd_attack[gun] as f32, me.cd_attack[burst] as f32, me.cd_attack[frost] as f32,
                            them.cd_move as f32, them.cd_dash as f32, them.cd_attack[gun] as f32, them.cd_attack[burst] as f32, them.cd_attack[frost] as f32,
                            power(me) as f32, power(them) as f32, chebyshev(me.pos, them.pos) as f32, out(me) as f32, out(them) as f32,
                            shots(x) as f32, shots(o) as f32, areas(x) as f32, areas(o) as f32, turn(x).0, turn(x).1,
                            lead(k + 1) - lead(k), lead(k + 3) - lead(k), lead(k + 5) - lead(k), lead(k + 10) - lead(k), lead(k + 20) - lead(k), lead(k + 40) - lead(k),
                            result.map_or(0.0, |w| if w as usize == x + 1 { 1.0 } else { -1.0 }), (n - k) as f32,
                            sees as u8 as f32, by_step as u8 as f32, by_dash as u8 as f32, slams[k][o] as u8 as f32, turn(o).0, turn(o).1,
                            v0, gain(x), gain(o), price[turn(x).0 as usize], if may == 0 { 0.0 } else { cheapest },
                            costs[turn(x).0 as usize], costs.iter().copied().fold(0.0, f32::max),
                            more(&danger.push), more(&danger.shot), more(&danger.air), raw(x), raw(o), plays as u8 as f32,
                            pads[0], pads[1] * side, pads[2], pads[3] * side, pads[4], pads[5] * side, pads[6], pads[7] * side,
                            ways[0], ways[1], ways[2], ways[3], ways[4], ways[5], ways[6], ways[7],
                        ];
                        if on {
                            a.extend(row);
                        }
                        if by_step || by_dash {
                            b.extend(row);
                        }
                    }
                }
                for (f, v) in [(&turns, &a), (&sure, &b)] {
                    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
                    f.lock().unwrap().write_all(&bytes).unwrap();
                }
            });
        }
    });
    eprintln!("{} games, {} not used", games.len(), odd.into_inner());
}
