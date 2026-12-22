//! traps: positions out of real games just before a fighter was slammed into a wall or hit by a
//! shot from out of its sight (or, asked for with --kinds pad, before the other fighter took a
//! pad), as starting points for training games (`arena`, ARENA_SETUP).
//!
//!   traps --map columns-21 --list FILES.txt --out TRAPS.az [--back 3,6,10] [--kinds slam,hidden]
//!         [--attacker NAME] [--victim NAME] [--gap 20] [--max N] [--every 25] [--pads health]
//!         [--fresh 2]
//!
//! FILES.txt names replays in the ladder's format, one a line (.jsonl, or .jsonl.gz read through
//! `gzip -dc`). Each replay of that map is played on the engine; at every wall slam, and every
//! hit by a projectile whose shooter the victim could not see when it landed (and, with kind
//! `pad`, every pickup, the fighter who did not get it counting as the victim), the game is cut
//! --back ticks before (each of the numbers given), and the turns up to there are saved in
//! azgen's format (`azdata::GameLog`: the seed and every tick's turns, no lessons, result 0).
//! The arena replays those turns with both bots' trackers watching, then lets the bots play on
//! from there: the training game starts in the trap, with each side knowing what it would know.
//!
//! With kind `tick` the game is also cut every --every ticks (from a tick that differs from
//! game to game), whatever is happening: positions real games reach, of every sort, so that
//! training games do not all begin from the two spawns and visit only what the learner does.
//!
//! With kind `dashshot` the incidents are the ranged hits that land in the very tick their
//! shooter dashed and fired (a dash of 3 tiles and a shot from 4 or 5 tiles lands in the firing
//! tick; a fighter whose move is on cooldown cannot step out of it); the hit fighter is the
//! victim. songbirdx_com makes its open-map damage lead with these: 503 in 335 of its arena-21
//! games (Dec 9-18).
//!
//! --pads health (or power) keeps, of the pickups, only those of that kind of pad. A start cut
//! shortly before a pickup is mostly a race already decided: in songbirdx_com's arena-21 games
//! of Dec 9-16 the other fighter was the nearer one 6 to 22% of the time at 6 to 20 ticks
//! before the pickup.
//!
//! --fresh N keeps, of the pickups, only those of a pad that had been out for at most N ticks
//! (0: taken on the tick it appeared): the fighter was standing by when the pad came back.
//! That is where songbirdx_com's lead in health pads on arena-21 lies. In its 143 games against
//! our two bots there (Dec 9-12 and Dec 15-16) it took 0.66 health pads a game within 2 ticks of
//! their appearing and we 0.22; pads that had been out longer both took alike (1.72 and 1.73).
//!
//! --attacker / --victim keep only incidents by / against a bot of that name (as the replay's
//! header names it); --gap keeps at most one incident per fighter in that many ticks (the
//! first). A summary goes to stderr: replays read, incidents by kind, positions written.

use std::io::Read;
use victris_engine::azdata::{GameLog, TickLog};
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn read(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").args(["-dc", path]).output().ok()?;
        String::from_utf8(out.stdout).ok()
    } else {
        let mut s = String::new();
        std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let map = arg(&args, "--map").unwrap_or_else(|| "columns-21".into());
    let list = arg(&args, "--list").expect("--list FILES.txt");
    let out = arg(&args, "--out").expect("--out TRAPS.az");
    let backs: Vec<i32> = arg(&args, "--back").unwrap_or_else(|| "3,6,10".into()).split(',').filter_map(|v| v.trim().parse().ok()).collect();
    let kinds = arg(&args, "--kinds").unwrap_or_else(|| "slam,hidden".into());
    let (want_slam, want_hidden, want_pad) = (kinds.contains("slam"), kinds.contains("hidden"), kinds.contains("pad"));
    let want_tick = kinds.contains("tick");
    // kind `dashshot`: a ranged hit in the very tick its shooter dashed and fired (the dash shot:
    // a dash of 3 tiles and a shot from 4 or 5 tiles lands in the firing tick; a fighter whose
    // move is on cooldown cannot step out of it). The hit fighter is the victim.
    let want_dashshot = kinds.contains("dashshot");
    let every: i32 = arg(&args, "--every").and_then(|v| v.parse().ok()).unwrap_or(25).max(1);
    let attacker = arg(&args, "--attacker");
    let victim = arg(&args, "--victim");
    // with kind `pad`: only pickups of this kind of pad ("health" or "power"); not given: both
    let pads_of = arg(&args, "--pads");
    // with kind `pad`: only pickups of a pad that had been out at most this many ticks
    let fresh: Option<i32> = arg(&args, "--fresh").and_then(|v| v.parse().ok());
    let gap: i32 = arg(&args, "--gap").and_then(|v| v.parse().ok()).unwrap_or(20);
    let max: usize = arg(&args, "--max").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let files: Vec<String> = std::fs::read_to_string(&list).expect("--list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();

    let (mut read_n, mut of_map, mut slams, mut hidden, mut pads) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut dashshots = 0usize;
    let mut cuts = 0usize;
    let mut bytes = Vec::new();
    let mut written = 0usize;
    'files: for f in &files {
        let Some(text) = read(f) else { continue };
        read_n += 1;
        let Ok(r) = parse_replay(&text) else { continue };
        if r.engine.map.name != map {
            continue;
        }
        of_map += 1;
        let e = &r.engine;
        let name = |x: usize| r.bots.get(x).cloned().unwrap_or_default();
        let mut s = e.new_match(r.seed);
        let mut events = Vec::new();
        let mut last = [i32::MIN / 2; 2];
        // the tick each pad last appeared on
        let mut appeared = [i32::MIN / 2; victris_engine::map::MAX_PADS];
        let mut turns: Vec<[victris_engine::RawTurn; 2]> = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let tick = s.tick;
            if want_tick && tick >= 10 && (tick as i64 + r.seed.rem_euclid(every as i64)) % every as i64 == 0 {
                let ticks: Vec<TickLog> = turns.iter().map(|t| TickLog { turns: *t, q: None, pol: None, guess: [None; 2] }).collect();
                GameLog { seed: r.seed, z: 0, ticks }.write(&mut bytes);
                cuts += 1;
                written += 1;
                if written >= max {
                    break 'files;
                }
            }
            turns.push(t.turns);
            e.step_events(&mut s, &t.turns, &mut events);
            for ev in &events {
                if let Event::PickupSpawn { pad, .. } = ev {
                    if let Some(a) = appeared.get_mut(*pad as usize) {
                        *a = tick;
                    }
                }
                let (by, on, kind) = match ev {
                    Event::WallSlam { attacker, target, .. } if want_slam => (*attacker as usize - 1, *target as usize - 1, 0),
                    Event::Hit { attacker, target, attack, .. }
                        if want_hidden
                            && matches!(e.rules.attacks[*attack as usize].kind, AttackKind::Projectile { .. })
                            && !can_see(&e.rules, &e.map, s.fighters[*target as usize - 1].pos, s.fighters[*attacker as usize - 1].pos) =>
                    {
                        (*attacker as usize - 1, *target as usize - 1, 1)
                    }
                    Event::Hit { attacker, target, attack, .. }
                        if want_dashshot
                            && matches!(e.rules.attacks[*attack as usize].kind, AttackKind::Projectile { .. })
                            && events.iter().any(|x| matches!(x, Event::Dash { fighter, .. } if fighter == attacker))
                            && events.iter().any(|x| matches!(x, Event::Attack { fighter, attack: fired, .. } if fighter == attacker && fired == attack)) =>
                    {
                        (*attacker as usize - 1, *target as usize - 1, 3)
                    }
                    Event::Pickup { fighter, pad: which, kind: pad, .. } if want_pad && (1..=2).contains(fighter) && pads_of.as_deref().is_none_or(|p| p == pad.name()) => {
                        if fresh.is_some_and(|n| tick - appeared.get(*which as usize).copied().unwrap_or(i32::MIN / 2) > n) {
                            continue;
                        }
                        (*fighter as usize - 1, 2 - *fighter as usize, 2)
                    }
                    _ => continue,
                };
                if by > 1 || on > 1 || by == on {
                    continue;
                }
                if attacker.as_ref().is_some_and(|a| *a != name(by)) || victim.as_ref().is_some_and(|v| *v != name(on)) {
                    continue;
                }
                if tick - last[on] < gap {
                    continue;
                }
                last[on] = tick;
                match kind {
                    0 => slams += 1,
                    1 => hidden += 1,
                    3 => dashshots += 1,
                    _ => pads += 1,
                }
                for b in &backs {
                    let start = tick - b;
                    if start < 1 {
                        continue;
                    }
                    let ticks: Vec<TickLog> = turns[..start as usize].iter().map(|t| TickLog { turns: *t, q: None, pol: None, guess: [None; 2] }).collect();
                    GameLog { seed: r.seed, z: 0, ticks }.write(&mut bytes);
                    written += 1;
                    if written >= max {
                        break 'files;
                    }
                }
            }
        }
    }
    std::fs::write(&out, &bytes).expect("--out");
    eprintln!("traps {map}: {read_n} replays read, {of_map} of this map; {slams} wall slams, {hidden} hidden hits, {pads} pads taken, {dashshots} dash shots, {cuts} cuts by the clock; {written} positions in {out}");
}
