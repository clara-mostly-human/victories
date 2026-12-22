use super::client::Client;
use super::serve::{in_a_match, listen, route, World};
use super::*;
use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MS: u64 = 1000;

/// A bot with the opponent in sight at `away` tiles (0: out of sight for long) and `ahead` hp up,
/// one clear best move, a weak opponent, its whole clock, no lines kept.
fn need(away: i64, ahead: i64) -> Need {
    Need { tick: 100, seen: away > 0, away: (away > 0).then_some(away), lost: Some(if away > 0 { 0 } else { 60 }), hp: Some([80 + ahead, 80]), gap: Some(0.9), asked_ms: 450.0, cap_ms: 450.0, have: 0 }
}

fn router(fast: usize, bots: &[&str]) -> Router {
    let mut r = Router::new(Rules { fast, ..Rules::default() });
    for (i, b) in bots.iter().enumerate() {
        r.hear(i as u64 + 1, Say::Hi { bot: b.to_string() }, 0);
        r.hear(i as u64 + 1, Say::Match { id: format!("g{i}"), map: "arena-21".into(), opponent: "x".into() }, 0);
    }
    r
}

fn think(r: &mut Router, id: u64, n: Need, now: u64) -> Vec<Grant> {
    r.hear(id, Say::Think { n: now, most: 1, can: None, need: n }, now)
}
fn ponder(r: &mut Router, id: u64, now: u64) -> Vec<Grant> {
    r.hear(id, Say::Ponder { n: now, most: 1, ms: 1500.0, lines: None }, now)
}
fn rest(r: &mut Router, id: u64, now: u64) -> Vec<Grant> {
    r.hear(id, Say::Rest { n: now, lines: None }, now)
}

fn points(n: &Need) -> f64 {
    Rules::default().points(n, None).total()
}

// ---- Mike's rules, one by one ----------------------------------------------------------------

#[test]
fn a_bot_that_asks_alone_gets_everything() {
    for n in [need(3, 0), need(0, 60)] {
        let mut r = router(4, &["a", "b", "c", "d", "e"]);
        let g = r.hear(2, Say::Think { n: 7, most: 4, can: None, need: n }, 0);
        assert_eq!(g, vec![Grant { id: 2, n: 7, part: Part { cores: 4, ..Part::WHOLE }, for_us: 550 * MS }]);
    }
}

#[test]
fn close_by_comes_before_not_in_sight() {
    let (a, b) = (need(3, 0), need(0, 0));
    assert!(points(&a) > points(&b));
    // whoever asks first
    for order in [[1u64, 2], [2, 1]] {
        let mut r = router(4, &["a", "b"]);
        for (k, id) in order.iter().enumerate() {
            think(&mut r, *id, if *id == 1 { a.clone() } else { b.clone() }, k as u64 * MS);
        }
        assert!(r.part(1).0 > 1.9 * r.part(2).0, "{:?} {:?}", r.part(1), r.part(2));
        assert!((r.part(1).0 + r.part(2).0 - 1.0).abs() < 1e-6);
    }
}

#[test]
fn even_or_behind_comes_before_twenty_ahead() {
    for away in [0, 3, 5, 8] {
        for b in [0, -10, -60] {
            assert!(points(&need(away, b)) > points(&need(away, 20)));
            for order in [[1u64, 2], [2, 1]] {
                let mut r = router(4, &["a", "b"]);
                for (k, id) in order.iter().enumerate() {
                    think(&mut r, *id, need(away, if *id == 1 { 20 } else { b }), k as u64 * MS);
                }
                assert!(r.part(2).0 > 1.3 * r.part(1).0, "{away} tiles, b {b} hp: {:?} {:?}", r.part(1), r.part(2));
            }
        }
    }
}

#[test]
fn an_idle_bot_frees_its_share() {
    let mut r = router(5, &["a", "b", "c", "d"]);
    for id in 1..=4 {
        think(&mut r, id, need(5, 0), id);
    }
    let x = |r: &Router| [1, 2, 3, 4].map(|i| (r.part(i).0 * 100.0).round());
    assert_eq!(x(&r), [25.0; 4]);
    // two of them stop: theirs goes to the others
    rest(&mut r, 3, 5);
    r.hear(4, Say::Over, 6);
    assert_eq!(x(&r), [50.0, 50.0, 0.0, 0.0]);
    // and goes back when one starts again
    think(&mut r, 3, need(5, 0), 7);
    assert_eq!(x(&r), [33.0, 33.0, 33.0, 0.0]);
}

#[test]
fn the_small_signals_never_outweigh_one_of_mikes_rules() {
    let r = Rules::default();
    let small = r.unclear + r.dying + r.strong + r.clock;
    assert!(small < r.even, "{small}");
    assert!(small < r.sight[0] - r.lost, "{small}");
    // everything small for the one, nothing small for the other
    let loud = |n: Need| r.points(&Need { gap: None, hp: n.hp.map(|h| [h[0] - 60, h[1] - 60]), cap_ms: 0.0, ..n }, Some(3400.0)).total();
    assert!(points(&need(3, 0)) > loud(need(0, 0)));
    assert!(points(&need(3, 0)) > loud(need(3, 20)));
    assert!(points(&need(0, 0)) > loud(need(0, 20)));
}

#[test]
fn the_small_signals_decide_between_alike_bots() {
    let r = Rules::default();
    let base = need(4, 0);
    let p = |n: &Need, rating: f64| r.points(n, Some(rating)).total();
    assert!(p(&Need { gap: Some(0.02), ..base.clone() }, 2000.0) > p(&base, 2000.0));
    assert!(p(&Need { hp: Some([20, 20]), ..base.clone() }, 2000.0) > p(&base, 2000.0));
    assert!(p(&base, 3400.0) > p(&base, 2000.0));
    assert!(p(&Need { cap_ms: 200.0, ..base.clone() }, 2000.0) > p(&base, 2000.0));
}

// ---- the sharing out -------------------------------------------------------------------------

#[test]
fn lines_count_and_not_only_points() {
    // the same at stake: who has 700,000 lines already leaves the chip to who has none, down to the floor
    let mut r = router(4, &["a", "b"]);
    think(&mut r, 1, Need { have: 900_000, ..need(3, 0) }, 0);
    think(&mut r, 2, need(3, 0), 1);
    assert!((r.part(1).0 - 0.05).abs() < 1e-6 && (r.part(2).0 - 0.95).abs() < 1e-6);
    // and one that has most of its move behind it and one that begins now have as many when each is due
    let mut r = router(4, &["a", "b"]);
    think(&mut r, 1, need(3, 0), 0);
    think(&mut r, 2, need(3, 0), 200 * MS);
    ponder(&mut r, 1, 450 * MS);
    ponder(&mut r, 2, 650 * MS);
    let lines = |id: u64| r.bots[&id].moved.as_ref().unwrap().total();
    assert!((0.98..1.02).contains(&(lines(1) / lines(2))), "{} {}", lines(1), lines(2));
}

#[test]
fn what_one_search_cannot_use_goes_to_the_others() {
    let mut r = router(4, &["a", "b", "c"]);
    r.rules.can = 0.6;
    think(&mut r, 1, need(2, 0), 0);
    assert_eq!(r.part(1), (0.6, Part::WHOLE), "nothing holds back who is alone");
    think(&mut r, 2, need(0, 60), 1);
    assert!((r.part(1).0 - 0.6).abs() < 1e-6 && (r.part(2).0 - 0.4).abs() < 1e-6, "{:?} {:?}", r.part(1), r.part(2));
    assert_eq!(r.part(1).1.wave, 1.0);
    // room for all that two can hand over: nobody holds back, whatever is at stake
    r.rules.can = 0.45;
    think(&mut r, 2, need(0, 60), 2);
    assert_eq!((r.part(1).1, r.part(2).1), (Part::WHOLE, Part::WHOLE));
}

#[test]
fn a_bot_that_waits_gives_way_to_bots_on_the_clock() {
    let mut r = router(4, &["a", "b", "c"]);
    think(&mut r, 1, need(3, 0), 0);
    assert!(ponder(&mut r, 1, 450 * MS)[0].part == Part::WHOLE, "alone it goes on with everything");
    think(&mut r, 2, need(0, 60), 451 * MS);
    assert_eq!((r.part(1).1, r.part(2).1), (Part::NONE, Part::WHOLE), "somebody is on the clock: it stands still");
    // both wait: by what hangs on the turn to come
    ponder(&mut r, 2, 500 * MS);
    assert!(r.part(1).0 > 0.9 && r.part(2).0 > 0.03, "{:?} {:?}", r.part(1), r.part(2));
    // and what those on the clock cannot use, it has
    r.rules.can = 0.6;
    think(&mut r, 2, need(0, 60), 501 * MS);
    assert!((r.part(1).0 - 0.4).abs() < 1e-6 && (r.part(2).0 - 0.6).abs() < 1e-6 && r.part(2).1.wave == 1.0);
}

#[test]
fn the_waves_on_the_gpu_follow_the_parts() {
    let ask = |can: f64| Ask { left: Some(1.0), weight: 1.0, lines: 0.0, speed: 1.0, can };
    let of = |x: &[f64]| parts(&vec![ask(1.0); x.len()], x, &vec![1; x.len()], 1.0, 4);
    let p = of(&[0.5, 0.5]);
    assert_eq!(p[0], Part { gpu: 0.5, wave: 1.0, out: 1, ane: 4, cores: 1 });
    assert_eq!(p[0], p[1]);
    let p = of(&[0.7, 0.3]);
    assert_eq!((p[0].out, p[0].wave, p[1].out, (p[1].wave * 100.0).round(), p[0].ane, p[1].ane), (2, 1.0, 1, 86.0, 6, 2));
    let p = of(&[0.4, 0.35, 0.25]);
    assert_eq!((p[0].out, p[0].wave, (p[1].wave * 1000.0).round(), p[2].wave), (1, 1.0, 875.0, 0.625));
    assert_eq!(p.iter().map(|p| p.ane).sum::<u8>(), 8);
    // spare cores go where there is the most for each core
    let p = parts(&vec![ask(1.0); 2], &[0.8, 0.2], &[4, 4], 1.0, 4);
    assert_eq!((p[0].cores, p[1].cores), (3, 1));
}

#[test]
fn parts_change_in_the_middle_of_a_move_and_who_loses_is_told_first() {
    let mut r = router(4, &["a", "b"]);
    assert_eq!(think(&mut r, 1, need(0, 0), 0), vec![Grant { id: 1, n: 0, part: Part::WHOLE, for_us: 550 * MS }]);
    let g = think(&mut r, 2, need(2, 0), 200 * MS);
    assert_eq!(g.iter().map(|g| g.id).collect::<Vec<_>>(), vec![1, 2]);
    assert!(g[0].part.gpu < 0.2 && g[0].for_us == 350 * MS, "{g:?}");
    // the second ends: the first, still thinking, has it all again
    let g = rest(&mut r, 2, 300 * MS);
    assert_eq!(g, vec![Grant { id: 1, n: 0, part: Part::WHOLE, for_us: 250 * MS }]);
}

#[test]
fn bots_that_do_not_report_keep_an_equal_part() {
    let mut r = router(4, &["a", "b"]);
    r.set_silent(2, 0);
    think(&mut r, 1, need(3, 0), MS);
    assert!((r.part(1).0 - 1.0 / 3.0).abs() < 1e-9 && r.part(1).1.wave == 1.0);
    think(&mut r, 2, need(3, 0), MS);
    assert!((r.part(1).0 - 0.25).abs() < 1e-6 && (r.part(2).0 - 0.25).abs() < 1e-6);
}

#[test]
fn a_bot_that_hangs_or_dies_leaves_nothing_behind() {
    let mut r = router(4, &["a", "b"]);
    think(&mut r, 1, need(3, 0), 0);
    think(&mut r, 2, need(0, 60), MS);
    // a says nothing more; b goes on moving
    assert!(r.expire(549 * MS).is_empty());
    think(&mut r, 2, need(0, 60), 549 * MS);
    let g = r.expire(550 * MS);
    assert_eq!((r.part(1).0, r.part(2).0), (0.0, 1.0));
    assert_eq!(g.iter().map(|g| (g.id, g.part)).collect::<Vec<_>>(), vec![(2, Part::WHOLE)]);
    // and one that dies in the middle of a move
    think(&mut r, 1, need(3, 0), 560 * MS);
    assert!(r.part(2).0 < 0.5);
    r.gone(1, 570 * MS);
    assert_eq!(r.part(2).0, 1.0);
}

#[test]
fn five_bots_on_four_cores() {
    let mut r = router(4, &["a", "b", "c", "d", "e"]);
    for id in 1..=5 {
        think(&mut r, id, need(3, 0), id);
    }
    assert!((1..=5).all(|id| r.part(id).1.cores == 1 && (r.part(id).0 - 0.2).abs() < 0.01), "whoever is on the clock searches");
    // one that waits then stands still: no core is left for it
    ponder(&mut r, 5, 10);
    assert_eq!(r.part(5).1, Part::NONE);
    assert!((1..=4).all(|id| (r.part(id).0 - 0.25).abs() < 0.01), "and what it had goes to the others");
}

#[test]
fn a_bots_speed_is_learned_from_its_reports() {
    let mut r = router(4, &["a"]);
    for k in 0..30u64 {
        let at = k * 600 * MS;
        think(&mut r, 1, Need { tick: k as i64, ..need(3, 0) }, at);
        r.hear(1, Say::Ponder { n: at, most: 1, ms: 100.0, lines: Some(1_350_000) }, at + 450 * MS);
        assert_eq!(r.bots[&1].lines, 1_350_000.0, "what the bot says counts, not what we reckoned");
    }
    assert!((r.bots[&1].speed.unwrap() - 3.0).abs() < 1e-6);
}

/// The parts are the best there are: no shift of a hundredth of the chip from one bot to another, in any stretch of time, makes
/// the sum of weight times log lines larger.
#[test]
fn no_other_way_to_share_is_worth_more() {
    let mut dice = dice();
    for _ in 0..300 {
        let n = 2 + dice(4) as usize;
        let asks: Vec<Ask> = (0..n).map(|_| Ask { left: Some(10_000.0 + dice(440_000) as f64), weight: 10.0 + dice(180) as f64, lines: dice(900_000) as f64, speed: 1.0 + dice(3) as f64, can: 1.0 }).collect();
        let due = |a: &Ask| a.left.unwrap();
        let first = asks.iter().map(due).fold(f64::INFINITY, f64::min);
        let x = plan(&asks, 1.0, 0.0);
        assert!((x.iter().sum::<f64>() - 1.0).abs() < 1e-3, "{x:?}");
        // what comes after the first due time, shared as well as can be, given the first stretch
        let after = |asks: &[Ask], x: &[f64], us: f64| -> Vec<Ask> { asks.iter().zip(x).map(|(a, x)| Ask { lines: a.lines.max(1000.0) + a.speed * x * us, left: Some(due(a) - us), ..*a }).collect() };
        let worth = |x: &[f64]| {
            let mut now = after(&asks, x, first);
            let mut sum = 0.0;
            loop {
                let (done, rest): (Vec<Ask>, Vec<Ask>) = now.iter().partition(|a| due(a) < 2000.0);
                sum += done.iter().map(|a| a.weight * a.lines.ln()).sum::<f64>();
                if rest.is_empty() {
                    return sum;
                }
                now = after(&rest, &plan(&rest, 1.0, 0.0), rest.iter().map(due).fold(f64::INFINITY, f64::min));
            }
        };
        let best = worth(&x);
        for i in 0..n {
            for j in 0..n {
                if i != j && x[i] >= 0.05 {
                    let mut y = x.clone();
                    y[i] -= 0.05;
                    y[j] += 0.05;
                    assert!(worth(&y) < best + 0.02 * asks[i].weight.max(asks[j].weight) * 0.05, "{asks:?} {x:?} {y:?} {} {best}", worth(&y));
                }
            }
        }
    }
}

fn dice() -> impl FnMut(u64) -> u64 {
    let mut x = 0x9e3779b97f4a7c15u64;
    move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) % n
    }
}

/// Months of play in a second: random bots that move, wait, rest, hang, die and come back.
#[test]
fn whatever_the_bots_do_the_parts_add_up() {
    let mut dice = dice();
    for (fast, can, way) in [(1usize, 1.0, Way::Ranked), (4, 1.0, Way::Ranked), (4, 0.45, Way::Ranked), (4, 1.0, Way::Even), (6, 0.7, Way::Clock)] {
        let mut r = router(fast, &[]);
        (r.rules.can, r.rules.way) = (can, way);
        let mut now = 0;
        let mut live: Vec<u64> = Vec::new();
        let mut told: HashMap<u64, (u64, Part)> = HashMap::new();
        let mut silent = 0;
        for step in 1..20_000u64 {
            now += dice(60) * MS;
            let mut grants = r.expire(now);
            let what = dice(100);
            let mut asker = None;
            if live.len() < 5 && what < 5 || live.is_empty() {
                r.hear(step, Say::Hi { bot: format!("b{step}") }, now);
                live.push(step);
            } else {
                let id = live[dice(live.len() as u64) as usize];
                if what < 7 {
                    live.retain(|k| *k != id);
                    told.remove(&id);
                    grants.extend(r.gone(id, now));
                } else if what < 9 {
                    silent = dice(3) as usize;
                    grants.extend(r.set_silent(silent, now));
                } else {
                    let need = Need { tick: step as i64, gap: (dice(2) == 0).then_some(dice(100) as f64 / 100.0), cap_ms: dice(500) as f64, have: dice(2) * dice(1_000_000), ..need(dice(9) as i64, dice(120) as i64 - 60) };
                    let most = 1 + dice(4) as usize;
                    let lines = (dice(2) == 0).then(|| dice(2_000_000));
                    let say = match what {
                        9..=54 => Say::Think { n: step, most, can: None, need },
                        55..=84 => Say::Ponder { n: step, most, ms: dice(1500) as f64, lines },
                        85..=94 => Say::Rest { n: step, lines },
                        _ => Say::Over,
                    };
                    if matches!(say, Say::Think { .. } | Say::Ponder { .. }) {
                        asker = Some(id);
                    }
                    grants.extend(r.hear(id, say, now));
                }
            }
            // every asker is answered
            assert!(asker.is_none_or(|a| grants.iter().any(|g| g.id == a && g.n == step)));
            for g in &grants {
                told.insert(g.id, (g.n, g.part));
            }
            let busy: Vec<u64> = live.iter().copied().filter(|id| r.doing(*id) != Doing::Rest).collect();
            let on_clock = busy.iter().filter(|id| r.doing(**id) == Doing::Think).count();
            let x: f64 = live.iter().map(|id| r.part(*id).0).sum();
            let whole = busy.len() as f64 / (busy.len() + silent).max(1) as f64;
            // all of it is given out, unless they cannot use it all
            let could = if way == Way::Clock && on_clock > 0 { on_clock } else { busy.len() } as f64 * can;
            assert!(busy.is_empty() || (x - whole.min(could)).abs() < 1e-3 || fast < busy.len() + silent && x <= whole + 1e-6, "{x} of {whole}, {could}, {} busy", busy.len());
            // nobody on the clock is without a core and its floor, and at least one search is not held back
            for id in &busy {
                let (x, p) = r.part(*id);
                assert!(r.doing(*id) == Doing::Ponder || p.cores >= 1 && x >= r.rules.floor.min(can) * 0.99 && !(way == Way::Ranked && x < 0.05 * whole * 0.99), "{x} {p:?}");
                assert!((0.0..=1.0).contains(&p.gpu) && (0.0..=1.0).contains(&p.wave) && p.out <= 2 && p.ane <= 8 && (p.cores == 0) == (p.gpu == 0.0));
                // what it was told last is as good as what the router counts it as
                assert!(told[id].1.like(&p), "{:?} {p:?}", told[id]);
            }
            assert!(busy.is_empty() || busy.iter().any(|id| r.part(*id).1.wave == 1.0));
            let cores: usize = busy.iter().map(|id| r.part(*id).1.cores as usize).sum();
            assert!(way == Way::Even || cores <= fast.saturating_sub(silent).max(on_clock.max(1)), "{cores} of {fast} cores, {on_clock} on the clock, {silent} silent");
            r.done.clear();
        }
    }
}

#[test]
fn a_move_is_written_down_with_what_it_saw_and_got() {
    let mut r = router(4, &["a", "b"]);
    r.ratings.insert("x".into(), 2900.0);
    think(&mut r, 1, Need { gap: None, ..need(0, 0) }, 0);
    think(&mut r, 2, need(2, 0), 150 * MS);
    r.hear(1, Say::Ponder { n: 5, most: 1, ms: 1500.0, lines: Some(500_000) }, 450 * MS);
    rest(&mut r, 2, 600 * MS);
    rest(&mut r, 1, 700 * MS);
    think(&mut r, 1, Need { tick: 101, have: 250_000, ..need(3, 0) }, 710 * MS);
    r.hear(1, Say::Over, 800 * MS);
    let m = &r.done[0];
    assert_eq!((m.bot.as_str(), m.first, m.changes, m.think_us, m.ponder_us, m.lines), ("a", 1.0, 1, 450 * MS, 250 * MS, Some(500_000)));
    assert!(m.part() > 0.33 && m.part() < 0.7, "all of it for 150 ms, and less for 300: {}", m.part());
    let v = m.to_json(1_000_000);
    assert_eq!((v["ts"].as_i64(), v["points"].as_f64(), v["seen"].as_bool(), v["lines"].as_u64()), (Some(1_000_000), Some(80.0), Some(false), Some(500_000)));
    // the next move says how much was kept: of the lines of the move and of the wait after it
    let k = r.done[1].kept.unwrap();
    assert!(k < 0.5 && k > 0.3, "{k}");
    // and what is written can be read back and shared out again, to the same end
    r.hear(2, Say::Over, 800 * MS);
    let moves: Vec<Moved> = r.done.iter().map(|m| replay::from_json(&m.to_json(0)).unwrap()).collect();
    assert_eq!(moves.iter().map(|m| m.others.len()).collect::<Vec<_>>(), r.done.iter().map(|m| m.others.len()).collect::<Vec<_>>());
    let again = replay::run(&moves, r.rules.clone(), &[]);
    let of = |all: &[Moved], b: &str| all.iter().find(|m| m.bot == b).map(|m| ((m.part() * 100.0).round(), m.first, m.points.total())).unwrap();
    for b in ["a", "b"] {
        assert_eq!(of(&again, b), of(&r.done, b));
    }
}

#[test]
fn settings_come_from_the_fleets_file() {
    let r = Rules::from_json(&serde_json::json!({ "chip": { "fast": 6, "near": 2, "sight": [90, 50, 30], "way": "even", "even": 70, "ratings": [2000, 2500], "lead": -4, "can": 0.6, "floor": 7, "tilt": 0.5 } }));
    assert_eq!((r.fast, r.near, r.sight, r.way, r.even, r.ratings, r.lead), (6, 2, [90.0, 50.0, 30.0], Way::Even, 70.0, [2000.0, 2500.0], 20.0));
    assert_eq!((r.can, r.floor, r.tilt), (0.6, 1.0, 0.5));
    assert_eq!(Rules::from_json(&serde_json::json!({})), Rules::default());
}

#[test]
fn who_is_in_a_match_is_read_with_care() {
    let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
    let row = |b: &str, ts: i64, on: bool| (b.to_string(), ts, serde_json::json!({ "flow": { "in_match": on } }));
    let now = 1_000_000;
    let rows = vec![row("*", now - 1000, false), row("a", now - 500, true), row("b", now - 500, false), row("c", now - 60_000, true)];
    assert_eq!(in_a_match(&names, &rows, now), vec!["a".to_string()]);
    // nobody knows: they all may be
    assert_eq!(in_a_match(&names, &rows, now + 30_000), names);
    assert_eq!(in_a_match(&names, &[], now), names);
}

// ---- the process and the bot's side, over a real socket --------------------------------------

struct Live {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    world: Arc<Mutex<World>>,
    moves: Arc<Mutex<Vec<Moved>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Live {
    fn start(name: &str) -> Live {
        let path = std::env::temp_dir().join(format!("chip-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Live::at(path)
    }
    fn at(path: PathBuf) -> Live {
        let listener = listen(&path).unwrap();
        let (stop, world, moves) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(World::default())), Arc::new(Mutex::new(Vec::new())));
        let (s, w, m) = (stop.clone(), world.clone(), moves.clone());
        let thread = std::thread::spawn(move || route(listener, w, |x, _| m.lock().unwrap().push(x), &|| s.load(SeqCst)));
        Live { path, stop, world, moves, thread: Some(thread) }
    }
    fn client(&self, bot: &str) -> (Client, Has) {
        client(&self.path, bot)
    }
    fn end(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

/// What a bot's search was told last.
type Has = Arc<Mutex<Part>>;
fn has(h: &Has) -> Part {
    *h.lock().unwrap()
}
fn client(path: &std::path::Path, bot: &str) -> (Client, Has) {
    let has: Has = Arc::new(Mutex::new(Part::NONE));
    let h = has.clone();
    (Client::start(path.to_path_buf(), bot, Box::new(move |p| *h.lock().unwrap() = p)), has)
}
/// Everything, as the router says it to a bot alone that can use three cores (without a router it has one).
const ALL: Part = Part { cores: 3, ..Part::WHOLE };

impl Drop for Live {
    fn drop(&mut self) {
        self.end();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Waits (at most two seconds) for something to become true; how long it took.
fn soon(what: &str, f: impl Fn() -> bool) -> Duration {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(2), "never: {what}");
        std::thread::sleep(Duration::from_micros(100));
    }
    t.elapsed()
}

#[test]
fn a_bot_asks_is_answered_and_gives_way_to_one_that_needs_it_more() {
    let live = Live::start("ask");
    live.world.lock().unwrap().rules = Some(Rules { fast: 3, ..Rules::default() });
    let ((a, on_a), (b, on_b)) = (live.client("a"), live.client("b"));
    assert_eq!((has(&on_a), has(&on_b)), (Part::WHOLE, Part::WHOLE), "everything from the first moment");
    soon("both linked", || a.linked() && b.linked());
    a.game("g1", "arena-21", "x");
    b.game("g2", "arena-21", "y");
    std::thread::sleep(Duration::from_millis(250));
    a.think(3, None, &need(0, 0));
    soon("a has it all", || has(&on_a) == ALL);
    b.think(3, None, &need(2, 0));
    soon("b has more than a", || has(&on_b).gpu > 0.6 && has(&on_b).cores == 2 && has(&on_a).gpu < 0.4 && has(&on_a).wave < 1.0);
    b.rest(Some(100_000));
    soon("a has it all again", || has(&on_a) == ALL);
    assert_eq!(has(&on_b), Part::WHOLE, "for its next move, whatever comes");
    a.ponder(3, 1500, Some(700_000));
    soon("a goes on with it all while it waits", || has(&on_a) == ALL);
    b.think(3, None, &need(2, 0));
    soon("until b begins", || has(&on_a).gpu < 0.3);
    let line = a.over();
    assert_eq!(has(&on_a), Part::WHOLE);
    assert!(line["gpu"].as_f64().unwrap() > 0.3, "{line}");
    assert_eq!((line["asked"].as_u64(), line["router_lost"].as_u64(), line["router"].as_bool()), (Some(1), Some(0), Some(true)));
    soon("a's move is written down", || live.moves.lock().unwrap().len() == 2);
    let moves = live.moves.lock().unwrap();
    let m = moves.iter().find(|m| m.bot == "a").unwrap();
    assert_eq!((m.opponent.as_str(), m.lines), ("x", Some(700_000)));
}

#[test]
fn asking_takes_far_less_than_a_millisecond_with_and_without_a_router() {
    let mut live = Live::start("fast");
    let (c, on) = live.client("a");
    soon("linked", || c.linked());
    let time = |c: &Client| {
        let mut all: Vec<Duration> = (0..2000)
            .map(|_| {
                let t = Instant::now();
                c.think(3, None, &need(3, 0));
                let took = t.elapsed();
                std::thread::sleep(Duration::from_micros(200));
                took
            })
            .collect();
        all.sort();
        (all[1000], all[1980])
    };
    let with = time(&c);
    soon("answered", || has(&on) == ALL);
    // the router is stopped without a word: the bot has what it has without one, and goes on
    live.end();
    soon("by itself", || has(&on) == Part::WHOLE && !c.linked());
    let without = time(&c);
    eprintln!("asking: with a router {with:?} (half of the asks), {:?} (99%); without {:?}, {:?}", with.1, without.0, without.1);
    assert!(with.0 < Duration::from_micros(500) && without.0 < Duration::from_micros(500));
    assert_eq!(has(&on), Part::WHOLE);
}

#[test]
fn a_router_that_comes_back_is_found_again_and_told_the_match() {
    let mut live = Live::start("back");
    let (c, on) = live.client("a");
    soon("linked", || c.linked());
    c.game("g7", "arena-21", "songbirdx_com");
    live.end();
    soon("on its own", || !c.linked());
    let live = Live::at(live.path.clone());
    soon("linked again", || c.linked());
    std::thread::sleep(Duration::from_millis(250));
    c.think(3, None, &need(3, 0));
    soon("answered", || has(&on) == ALL);
    assert_eq!(c.over()["router_lost"].as_u64(), Some(1));
    soon("written down", || live.moves.lock().unwrap().first().is_some_and(|m| m.match_id == "g7" && m.opponent == "songbirdx_com"));
}

/// A router that takes the call and then says nothing (hung), and one that never reads at all.
#[test]
fn a_router_that_hangs_costs_the_bot_nothing() {
    let path = std::env::temp_dir().join(format!("chip-hung-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let (c, on) = client(&path, "a");
    let (mut s, _) = listener.accept().unwrap();
    soon("linked", || c.linked());
    // an answer with 60 ms left on it, and then silence: the bot is not held back any longer than that
    c.think(3, None, &need(3, 0));
    s.write_all(b"{\"n\":1,\"gpu\":0.05,\"wave\":0.1,\"out\":1,\"ane\":0,\"cores\":1,\"ms\":60}\n").unwrap();
    soon("held back", || has(&on) == Part { gpu: 0.05, wave: 0.1, out: 1, ane: 0, cores: 1 });
    let t = soon("back to everything", || has(&on) == Part::WHOLE);
    assert!(t < Duration::from_millis(150), "{t:?}");
    // an answer to an older question, rubbish, parts that make no sense and half a line change nothing
    c.think(3, None, &need(3, 0));
    s.write_all(b"{\"n\":1,\"gpu\":0,\"wave\":0,\"out\":0,\"ane\":0,\"cores\":0,\"ms\":500}\nrubbish\n{\"n\":2,\"gpu\":-3,\"wave\":1,\"out\":1,\"ane\":1,\"cores\":1,\"ms\":500}\n{\"n\":2,\"ms\":500}\n{\"n\":2,\"gpu\":0.5,\"wa").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(has(&on), Part::WHOLE);
    s.write_all(b"ve\":1,\"out\":1,\"ane\":4,\"cores\":2,\"ms\":500}\n").unwrap();
    soon("half", || has(&on) == Part { gpu: 0.5, wave: 1.0, out: 1, ane: 4, cores: 2 });
    // it never reads: the socket fills up, and no ask waits for it
    let mut worst = Duration::ZERO;
    for _ in 0..5000 {
        let t = Instant::now();
        c.think(3, None, &need(3, 0));
        worst = worst.max(t.elapsed());
    }
    eprintln!("5,000 asks to a router that never reads: the slowest {worst:?}");
    assert!(worst < Duration::from_millis(50), "{worst:?}");
    assert_eq!(has(&on), Part::WHOLE);
    let _ = std::fs::remove_file(&path);
}

/// Bots that send rubbish, half lines, too much, or never read their answers, beside one that behaves.
#[test]
fn a_bad_bot_does_not_hold_up_the_others() {
    let live = Live::start("bad");
    live.world.lock().unwrap().rules = Some(Rules { fast: 4, ..Rules::default() });
    let (good, on) = live.client("good");
    soon("linked", || good.linked());
    let mut rude = UnixStream::connect(&live.path).unwrap();
    rude.write_all(b"\n\nnot json\n{\"t\":\"think\"}\n{\"t\":\"hi\",\"bot\":\"rude\"}\n{\"t\":\"dance\"}\n{\"t\":\"think\",\"n\":1,\"most\":3,\"cap\":1e300}\n{\"t\":\"thi").unwrap();
    let mut long = UnixStream::connect(&live.path).unwrap();
    let _ = long.write_all(&vec![b'x'; 300_000]);
    // one that asks for ever and never reads
    let mut deaf = UnixStream::connect(&live.path).unwrap();
    let _ = deaf.set_write_timeout(Some(Duration::from_millis(200)));
    let _ = deaf.write_all(b"{\"t\":\"hi\",\"bot\":\"deaf\"}\n");
    for n in 0..20_000 {
        if deaf.write_all(format!("{{\"t\":\"think\",\"n\":{n},\"most\":3,\"cap\":450}}\n").as_bytes()).is_err() {
            break;
        }
    }
    let mut worst = Duration::ZERO;
    for _ in 0..50 {
        good.think(3, None, &need(2, 0));
        worst = worst.max(soon("answered", || has(&on) != Part::WHOLE));
        std::thread::sleep(Duration::from_millis(2));
    }
    eprintln!("answers beside three bad bots: the slowest {worst:?}");
    assert!(worst < Duration::from_millis(100));
    // the long line's connection was closed on it
    let _ = long.set_read_timeout(Some(Duration::from_secs(1)));
    assert!(matches!(long.read(&mut [0u8; 16]), Ok(0) | Err(_)));
}

#[test]
fn one_router_at_a_time_and_a_dead_ones_socket_is_taken_over() {
    let mut live = Live::start("one");
    assert!(listen(&live.path).is_err());
    let mut s = UnixStream::connect(&live.path).unwrap();
    s.write_all(b"{\"t\":\"status\"}\n").unwrap();
    let mut line = String::new();
    std::io::BufReader::new(s).read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["fast"].as_u64(), Some(4));
    live.end();
    assert!(live.path.exists());
    assert!(listen(&live.path).is_ok());
}

/// A bot's process is killed in the middle of a move (its socket closes): the others have its
/// part within a few milliseconds.
#[test]
fn a_bot_that_is_killed_frees_its_part_at_once() {
    let live = Live::start("kill");
    let (b, on) = live.client("b");
    soon("linked", || b.linked());
    let mut a = UnixStream::connect(&live.path).unwrap();
    a.write_all(b"{\"t\":\"hi\",\"bot\":\"a\"}\n{\"t\":\"think\",\"n\":1,\"most\":3,\"seen\":true,\"away\":1,\"hp\":[50,90],\"cap\":9000}\n").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    b.think(3, None, &Need { cap_ms: 5000.0, ..need(0, 60) });
    std::thread::sleep(Duration::from_millis(50));
    assert!(has(&on).gpu < 0.5);
    drop(a);
    let t = soon("b has it all", || has(&on) == ALL);
    eprintln!("the part of a dead bot passed on after {t:?}");
    assert!(t < Duration::from_millis(50));
}
