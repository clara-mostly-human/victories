//! patterns TABLES games LIST OUT [--at-once 4] [--every 1] : what a position looks like, for each turn in sight and either side of the played games of LIST, beside what came of it.
//! patterns TABLES own LIST OUT [--at-once 4] [--part 2] : the same from lessons of the blind self-play (`ownlog`), each side by the position as it believed it;
//! one tick in `--part` of each side. At the end: what its own search made of the next 20 ticks on average (-1 lost to 1 won; past the end the result) and of this one, the hp of both
//! after 24 ticks and whether it won.
//! patterns TABLES shares LIST OUT [--at-once 4] [--part 2] : how the searches of the blind self-play shared their turns out in sight: game, tick, side, `look`, then the 17 moves (folded
//! over as in `moves`), of each the shares without a weapon and with each attack.
//! patterns TABLES turns LIST OUT [--at-once 4] [--part 20] : what the winner of a game chose: for one turn in sight in `--part` every turn it had, by the position after it (the other
//! makes its likeliest move). In front: turn, 1 for the one it played, the hp of this tick, 0.
//! patterns TABLES ways KEY OUT [--at-once 4] : the same for the positions each way of the played-out turns of KEY (json lines of `whatif`) leads to, by the other's likely moves.
//! patterns TABLES heals LIST OUT [--at-once 4] [--part 3] [--power 1] : the race to the health pads (or the power pads) of the played games: one turn in `--part`, a row of 24 for each pad (`race`).
//! patterns TABLES moves LIST OUT [--at-once 4] [--part 2] : what each side did in a turn in sight, for one turn in `--part`: `look` from its side, in front the game, the tick, its move
//! as if the map were folded over like the position (0 stand, 1 to 8 step, 9 to 16 dash) and its attack (-1 none; else its number and 10 times the move of the other's it goes for (`aimed`), 17: none), at the end how likely the habits held that move, their likeliest one,
//! how likely they held that, and how many moves it had.
//!   (--net NET: by what today's bot, a search of 1600 lines with that network, would do in the other's place, its weapons too, in place of the habits.
//!    --known 1: beside those, with odds -1, by what the other really did in the game.)
//! patterns TABLES soon LIST OUT [--at-once 4] : beside `games`, without the positions: a row of 6 for the same turns and sides: game, tick, side, the hp after 1, 3 and 6 ticks.
//! OUT: rows of f32, `WIDE` numbers of the position with four in front (games: game, tick, hp after 12 and after 24 ticks; ways: turn, way, odds, hp of this tick); of games at the end the hp of both after 12 and after 24 ticks and whether it won (1, -1, 0).

use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use victris_engine::crossing::onepass::oneturn::near_waits;
use victris_engine::geom::chebyshev;
use victris_engine::guess::{aimed, folded};
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, GOS};
use victris_engine::step::zone_radius_at;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, BEFORE, SEEN};
use victris_engine::pvnet::{PvNet, CLASSES};
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::patterns::{after, look, turns, WIDE};
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::tactics::{attack_of, by_habit};
use victris_engine::RawTurn;
use victris_exact::go_of;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::played;
use victris_engine::Engine;
use victris_exact::layers::Layers;

const PAD: usize = 86 - WIDE;
/// Over how many ticks after a turn of the self-play its searches are asked what they made of it.
const SAID: usize = 20;

/// The position of which fighter 0 knows `a` and fighter 1 `b`: of each what is its own.
fn joined(a: &State, b: &State) -> State {
    let mut s = *a;
    s.fighters[1] = b.fighters[1];
    let own = |s: &State, x: u8| -> (Vec<_>, Vec<_>) { (s.projectiles().iter().filter(|p| p.owner == x).copied().collect(), s.areas().iter().filter(|p| p.owner == x).copied().collect()) };
    let [(p, q), (v, w)] = [own(a, 0), own(b, 1)];
    let (p, q) = ([p, v].concat(), [q, w].concat());
    (s.n_projectiles, s.n_areas) = (p.len().min(s.projectiles.len()) as u8, q.len().min(s.areas.len()) as u8);
    p.iter().zip(&mut s.projectiles).for_each(|(p, to)| *to = *p);
    q.iter().zip(&mut s.areas).for_each(|(p, to)| *to = *p);
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", 3).unwrap();
    let list = std::fs::read_to_string(&args[2]).unwrap();
    let lines: Vec<&str> = list.lines().step_by(number("--every", 1)).collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap()));
    let (part, next) = (number("--part", 2), AtomicUsize::new(0));
    let near = near_waits(l.o.c.m);
    let known = number("--known", 0) > 0;
    let dark = number("--dark", 0) > 0;
    let value = args.windows(2).any(|a| a[0] == "--value" && a[1] == "1");
    let net = args.windows(2).find(|a| a[0] == "--net").map(|a| PvNet::load(std::path::Path::new(&a[1])).expect("cannot read the network"));
    let write = |rows: &[f32]| {
        let bytes: Vec<u8> = rows.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.lock().unwrap().write_all(&bytes).unwrap();
    };
    let game = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let (mut rows, mut lead, mut hps) = (Vec::new(), Vec::new(), Vec::new());
        let won = r.result.as_ref().and_then(|x| x.winner).map_or(0.0, |w| 3.0 - 2.0 * w as f32);
        for t in &r.ticks {
            if s.result.is_some() { break }
            let hp = |i: usize| s.fighters[i].hp.max(0) as f32;
            lead.push(hp(0) - hp(1));
            hps.push([hp(0), hp(1)]);
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            if s.fighters.iter().all(|f| f.alive) && can_see(&r.engine.rules, &r.engine.map, a, b) {
                (0..2).for_each(|x| rows.push((lead.len() - 1, x, look(&l.o, &r.engine, &s, x, &near))));
            }
            r.engine.step(&mut s, &t.turns);
        }
        lead.push((s.fighters[0].hp.max(0) - s.fighters[1].hp.max(0)) as f32);
        hps.push([0, 1].map(|i| s.fighters[i].hp.max(0) as f32));
        let mut all = Vec::with_capacity(rows.len() * (WIDE + PAD + 4));
        for (t, x, v) in rows {
            let after = |n: usize| (lead[(t + n).min(lead.len() - 1)] - lead[t]) * if x == 0 { 1.0 } else { -1.0 };
            all.extend([k as f32, t as f32, after(12), after(24)]);
            all.extend(v);
            let then = |n: usize| { let h = hps[(t + n).min(hps.len() - 1)]; [h[x], h[1 - x]] };
            all.extend(then(12));
            all.extend(then(24));
            all.push(won * if x == 0 { 1.0 } else { -1.0 });
        }
        write(&all);
        Some(())
    };
    let moves = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let mut all = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() { break }
            let f = &s.fighters;
            if (s.tick as usize + k) % part == 0 && f.iter().all(|f| f.alive) && can_see(&r.engine.rules, &r.engine.map, f[0].pos, f[1].pos) {
                for x in (0..2).filter(|x| f[*x].state == FState::Idle) {
                    let mut odds = by_habit(&l.o, &r.engine, &s, x, l.now());
                    let go = go_of(&t.turns[x]);
                    // (a move it may not make now is none)
                    let go = if odds.iter().any(|h| h.0 == go) { go } else { 0 };
                    odds.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let hit = odds.iter().find(|h| h.0 == go).map_or(0.0, |h| h.1);
                    let folded = |go: usize| folded(&r.engine, f[x].pos, go) as f32;
                    // (which move of the other's it goes for, 17 for none of them)
                    let attack = attack_of(&t.turns[x]).filter(|a| f[x].cd_attack[*a] == 0);
                    let aim = attack.and_then(|_| aimed(&l.o, &r.engine, &s, x, &RawTurn { attack: t.turns[x].attack, ..turn_of(go) })).map_or(17.0, folded);
                    all.extend([k as f32, s.tick as f32, folded(go), attack.map_or(-1.0, |a| a as f32 + 10.0 * aim)]);
                    all.extend(look(&l.o, &r.engine, &s, x, &near));
                    all.extend([hit, folded(odds[0].0), odds[0].1, odds.len() as f32, x as f32]);
                }
            }
            r.engine.step(&mut s, &t.turns);
        }
        write(&all);
        Some(())
    };
    let soon = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let (mut seen, mut lead) = (Vec::new(), Vec::new());
        for t in &r.ticks {
            if s.result.is_some() { break }
            lead.push((s.fighters[0].hp.max(0) - s.fighters[1].hp.max(0)) as f32);
            if s.fighters.iter().all(|f| f.alive) && can_see(&r.engine.rules, &r.engine.map, s.fighters[0].pos, s.fighters[1].pos) {
                seen.push(lead.len() - 1);
            }
            r.engine.step(&mut s, &t.turns);
        }
        lead.push((s.fighters[0].hp.max(0) - s.fighters[1].hp.max(0)) as f32);
        let mut all = Vec::with_capacity(seen.len() * 12);
        for t in seen {
            for (x, sign) in [(0, 1.0), (1, -1.0)] {
                all.extend([k as f32, t as f32, x as f32]);
                all.extend([1, 3, 6].map(|n| (lead[(t + n).min(lead.len() - 1)] - lead[t]) * sign));
            }
        }
        write(&all);
        Some(())
    };
    let own = |k: usize, path: &str| {
        for (n, g) in Game::read_all(&std::fs::read(path).ok()?).iter().enumerate() {
            let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0) as usize;
            // (each side is sure of its own hp; who lost by dying has none left)
            let mut hp = vec![[f32::NAN; 2]; last + 2];
            g.recs.iter().for_each(|r| hp[r.tick as usize][r.me as usize & 1] = r.s.fighters[r.me as usize & 1].hp.max(0) as f32);
            for t in 1..=last {
                (0..2).filter(|i| hp[t][*i].is_nan()).collect::<Vec<_>>().into_iter().for_each(|i| hp[t][i] = hp[t - 1][i]);
            }
            hp[last + 1] = hp[last];
            if g.z != 0 && last + 1 < l.e.rules.max_ticks as usize {
                hp[last + 1][(g.z > 0) as usize] = 0.0;
            }
            // (what each side's own search made of the ticks, for fighter 0; past the end the result)
            let mut said = vec![[f32::NAN; 2]; last + 1];
            g.recs.iter().for_each(|r| said[r.tick as usize][r.me as usize & 1] = r.q.unwrap_or(f32::NAN));
            let mut all = Vec::new();
            let mut by = vec![[None; 2]; last + 1];
            g.recs.iter().for_each(|r| by[r.tick as usize][r.me as usize & 1] = Some(&r.s));
            for r in g.recs.iter().filter(|r| r.kind != BEFORE && (r.tick as usize + r.me as usize) % part == 0 && r.s.fighters.iter().all(|f| f.alive)) {
                let sees = |s: &State| can_see(&l.e.rules, &l.e.map, s.fighters[0].pos, s.fighters[1].pos);
                // (out of sight the position as it really was, each side's half from its own lessons)
                let was = match by[r.tick as usize] {
                    [Some(a), Some(b)] if dark => Some(joined(a, b)).filter(|s| !sees(s)),
                    _ => None,
                };
                if was.is_none() && !sees(&r.s) { continue }
                let was = was.as_ref().unwrap_or(&r.s);
                let (t, x) = (r.tick as usize, r.me as usize);
                let lead = |t: usize| { let h = hp[t.min(last + 1)]; h[x] - h[1 - x] };
                if lead(t).is_nan() { continue }
                all.extend([(k * 1000 + n) as f32, t as f32, lead(t + 12) - lead(t), lead(t + 24) - lead(t)]);
                all.extend(look(&l.o, l.e, was, x, &near));
                let (sign, won) = (if x == 0 { 1.0 } else { -1.0 }, g.z.signum() as f32);
                let next: Vec<f32> = (t + 1..=t + SAID).map(|t| said.get(t).map_or(won, |q| q[x])).filter(|q| !q.is_nan()).collect();
                let then = |n: usize| { let h = hp[(t + n).min(last + 1)]; [h[x], h[1 - x]] };
                all.extend([if next.is_empty() { f32::NAN } else { sign * next.iter().sum::<f32>() / next.len() as f32 }, sign * said[t][x]]);
                all.extend(then(24));
                all.push(sign * won);
            }
            write(&all);
        }
        Some(())
    };
    let shares = |k: usize, path: &str| {
        for (n, g) in Game::read_all(&std::fs::read(path).ok()?).iter().enumerate() {
            let mut all = Vec::new();
            for r in g.recs.iter().filter(|r| r.kind == SEEN && (r.tick as usize + r.me as usize) % part == 0 && r.s.fighters.iter().all(|f| f.alive)) {
                let (x, s) = (r.me as usize, &r.s);
                let sum: f32 = r.pol.iter().map(|p| *p as f32).sum();
                if sum == 0.0 || r.offer.iter().filter(|o| **o).count() < 2 || !can_see(&l.e.rules, &l.e.map, s.fighters[0].pos, s.fighters[1].pos) { continue }
                all.extend([(k * 1000 + n) as f32, r.tick as f32, x as f32]);
                all.extend(look(&l.o, l.e, s, x, &near));
                let mut row = [0.0f32; CLASSES];
                let weapons = CLASSES / GOS;
                (0..CLASSES).for_each(|c| row[folded(l.e, s.fighters[x].pos, c / weapons) * weapons + c % weapons] = r.pol[c] as f32 / sum);
                all.extend(row);
            }
            write(&all);
        }
        Some(())
    };
    let chosen = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let x = r.result.as_ref()?.winner? as usize - 1;
        let mut s = r.engine.new_match(r.seed);
        for t in &r.ticks {
            if s.result.is_some() { break }
            let f = &s.fighters;
            let dice = (k * 7919 + s.tick as usize * 104_729) % 1_000_003;
            if dice % part == 0 && f.iter().all(|f| f.alive) && f[x].cd_move * f[x].cd_dash == 0 && f[x].state == FState::Idle && can_see(&r.engine.rules, &r.engine.map, f[0].pos, f[1].pos) {
                let h = by_habit(&l.o, &r.engine, &s, 1 - x, l.now()).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
                let same = |a: &RawTurn, b: &RawTurn| (go_of(a), attack_of(a)) == (go_of(b), attack_of(b));
                let played = t.turns[x];
                let mut list = turns(&l.o, &r.engine, &s, x, h);
                list.retain(|a| !same(a, &played));
                list.insert(0, played);
                let mut all = Vec::with_capacity(list.len() * (WIDE + PAD + 4));
                for (n, turn) in list.iter().enumerate() {
                    let (hp, to) = after(&r.engine, &s, x, *turn, turn_of(h));
                    all.extend([(k * 600 + s.tick as usize) as f32, (n == 0) as i32 as f32, hp, 0.0]);
                    all.extend(to.map_or([0.0; WIDE], |to| look(&l.o, &r.engine, &to, x, &near)));
                    all.extend([0.0; PAD]);
                }
                write(&all);
            }
            r.engine.step(&mut s, &t.turns);
        }
        Some(())
    };
    let ways = |k: usize, line: &str| {
        let j: Value = serde_json::from_str(line).unwrap();
        let (tick, x) = (j["tick"].as_i64().unwrap() as i32, j["seat"].as_u64().unwrap() as usize);
        let r = parse_replay(&std::fs::read_to_string(j["game"].as_str().unwrap()).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        let real = if known { turns.next().map(|t| t[1 - x]) } else { None };
        // (what today's bot thinks of doing there, its shares)
        let shares: Option<Vec<(RawTurn, f32)>> = net.as_ref().map(|net| {
            let mut search = Search::new(l.e, net, PvConfig { lead_at: 256, ..Default::default() });
            search.iterate(&s, 1600);
            let mut v: Vec<(RawTurn, f32)> = search.root()[1 - x].iter().map(|v| (v.0, v.1 as f32)).collect();
            let all: f32 = v.iter().map(|v| v.1).sum();
            v.iter_mut().for_each(|v| v.1 /= all);
            v
        });
        let found = l.ahead(&s, x, 1).0?;
        let mut likely = found.replies.clone();
        likely.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut likely: Vec<(RawTurn, f32)> = shares.unwrap_or_else(|| likely.iter().map(|h| (turn_of(h.0), h.1)).collect());
        likely.sort_by(|a, b| b.1.total_cmp(&a.1));
        // (with --value 1 what the network makes of the position for `x`, in the first number after the look)
        let of = |to: &victris_engine::state::State| net.as_ref().filter(|_| value).map_or(0.0, |net| { let v = net.eval(l.e, to).v0; if x == 0 { v } else { -v } });
        let mut all = Vec::new();
        for (n, w) in j["ways"].as_array().unwrap().iter().enumerate().filter(|w| w.1["kind"] == "way") {
            let name = |a: Option<usize>| a.map(|a| l.e.rules.attacks[a].name.to_string());
            let Some(way) = found.list.iter().find(|f| w["go"] == go_name(f.go) && w["attack"].as_str().map(str::to_owned) == name(f.attack)) else { continue };
            let turn = played(&l.o, l.e, &s, x, way, &found.replies);
            let mut sum = 0.0;
            for (h, p) in &likely {
                if sum > 0.93 { break }
                sum += p;
                let mut t = [*h; 2];
                t[x] = turn;
                let mut to = s;
                l.e.step(&mut to, &t);
                let lost = [x, 1 - x].map(|i| (s.fighters[i].hp - to.fighters[i].hp) as f32);
                all.extend([k as f32, n as f32, *p, lost[1] - lost[0]]);
                let on = to.result.is_none() && to.fighters.iter().all(|f| f.alive);
                all.extend(if on { look(&l.o, l.e, &to, x, &near).to_vec() } else { vec![0.0; WIDE] });
                all.push(if on { of(&to) } else { 0.0 });
                all.extend([0.0; PAD - 1]);
            }
            // (what the other really did there, as if we had known: odds -1, only when asked for)
            if let Some(real) = real {
                let mut t = [real; 2];
                t[x] = turn;
                let mut to = s;
                l.e.step(&mut to, &t);
                let lost = [x, 1 - x].map(|i| (s.fighters[i].hp - to.fighters[i].hp) as f32);
                all.extend([k as f32, n as f32, -1.0, lost[1] - lost[0]]);
                all.extend(if to.result.is_none() && to.fighters.iter().all(|f| f.alive) { look(&l.o, l.e, &to, x, &near).to_vec() } else { vec![0.0; WIDE] });
                all.extend([0.0; PAD]);
            }
        }
        write(&all);
        Some(())
    };
    // tick, pad; then for both: turns to it on foot, turns with the dash, hp, the dash's wait, power-up left; whether they see each other, how far apart; clock of the
    // pad; radius of the zone when it can be had; who has it next (1: the first, -1: the second, 0: nobody), in how many ticks, for how much hp; the last tick, who won
    let kind = if number("--power", 0) > 0 { PadKind::Power } else { PadKind::Health };
    let race = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let (e, facts) = (&r.engine, l.o.c.facts);
        let mut s = e.new_match(r.seed);
        let pads: Vec<usize> = (0..e.map.pads.len()).filter(|p| e.map.pads[*p].kind == kind).collect();
        let (mut rows, mut had): (Vec<(i32, usize, Vec<f32>)>, Vec<(i32, usize, f32, f32)>) = (Vec::new(), Vec::new());
        for t in &r.ticks {
            if s.result.is_some() { break }
            if (s.tick as usize + k) % part == 0 && s.fighters.iter().all(|f| f.alive) {
                let ready = facts.m.waits.iter().position(|w| (w.step, w.dash, w.held) == (0, 0, 0)).unwrap();
                for p in &pads {
                    let (to, clock) = (e.map.pads[*p].pos, Facts::pad_clock(&s, *p));
                    let mut row = vec![k as f32, s.tick as f32, *p as f32];
                    for i in 0..2 {
                        let f = &s.fighters[i];
                        let held = if facts.at(&s, i).is_none() { (f.state_end - s.tick).max(f.cd_move).max(0) as usize } else { 0 };
                        let at = facts.at(&s, i).unwrap_or((facts.m.tile_at(f.pos), ready));
                        let power = if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick + 1).max(0) };
                        row.extend([(facts.steps_to(at, to) + held) as f32, (facts.turns_to(at, to) + held) as f32, f.hp as f32, f.cd_dash as f32, power as f32]);
                    }
                    let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
                    row.extend([can_see(&e.rules, &e.map, a, b) as i32 as f32, chebyshev(a, b) as f32, clock as f32, zone_radius_at(&e.rules, &e.map, s.tick + clock as i32) as f32]);
                    rows.push((s.tick, *p, row));
                }
            }
            let was = s;
            e.step(&mut s, &t.turns);
            for p in pads.iter().filter(|p| was.pads[**p].available && !s.pads[**p].available) {
                if let Some(i) = (0..2).find(|i| s.fighters[*i].pos == e.map.pads[*p].pos) {
                    had.push((was.tick, *p, 1.0 - 2.0 * i as f32, (e.rules.max_hp - was.fighters[i].hp).min(32) as f32));
                }
            }
        }
        let mut all = Vec::with_capacity(rows.len() * 24);
        let won = r.result.as_ref().and_then(|x| x.winner).map_or(0.0, |w| 3.0 - 2.0 * w as f32);
        for (tick, p, mut row) in rows {
            let next = had.iter().find(|h| h.1 == p && h.0 >= tick).map_or([0.0, 999.0, 0.0], |h| [h.2, (h.0 - tick) as f32, h.3]);
            row.extend(next);
            row.extend([s.tick as f32, won]);
            row.resize(24, 0.0);
            all.extend(row);
        }
        write(&all);
        Some(())
    };
    let one = || loop {
        let k = next.fetch_add(1, Ordering::Relaxed);
        let Some(line) = lines.get(k) else { break };
        let done = match &args[1][..] {
            "games" => game(k, line),
            "own" => own(k, line),
            "shares" => shares(k, line),
            "soon" => soon(k, line),
            "moves" => moves(k, line),
            "turns" => chosen(k, line),
            "heals" => race(k, line),
            _ => ways(k, line),
        };
        if done.is_none() { eprintln!("left out: {}", &line[..line.len().min(100)]) }
    };
    std::thread::scope(|sc| (0..number("--at-once", 4)).for_each(|_| { sc.spawn(one); }));
}
