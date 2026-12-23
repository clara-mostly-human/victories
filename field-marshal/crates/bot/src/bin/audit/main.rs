//! audit: `grow3` checked against a solver that shares nothing with it but the engine
//! (`plain.rs`), on real positions. The solver's own file is built in as it stands
//! (`tools/audit/build.sh` copies it), so what is checked is what fills the store.
//!
//!   audit worth --list FILES.txt --r 2 [--n 200] [--seed 1] [--maxdist 6] [--threads 4]
//!       the worth of N positions both ways; every one that differs is printed with the best
//!       turn the solver does not have
//!   audit lists --list FILES.txt --r 3 [--n 200]
//!       turns the rules allow that end differently from every turn on the solver's list
//!   audit keys --list FILES.txt --r 2 [--n 200]
//!       positions one or two random ticks on from real ones: do two with one key differ in worth
//!   audit frost --list FILES.txt
//!       does frost thrown with 3 ticks left or fewer ever change hp
//!   audit real --list FILES.txt --r 2
//!       the turns really played put on both lists: does the worth move
//!   audit raw --list FILES.txt --r 1 [--far 50] [--mine 1]
//!       the solver's own answer (its worth and both its mixes) against EVERY turn the server
//!       takes, valid or not: every pairing of move and dash, every attack, every target tile
//!       up to --far tiles outside the map (1000 is all there are), each played by the engine
//!       against each turn of the other's mix. No list, nothing told apart, nothing left out.
//!       What is left after the first tick is worth what `plain.rs` says (nothing is left at
//!       --r 1, so that is the engine alone). --mine 1: the same for this checker's own answer,
//!       which tests everything `plain.rs` leaves out or puts together.
//!   --slabs 1: the solver also works out its quick bounds the long way (SLAB WRONG)
//!   --folds 1: the solver also plays every pair of turns it would answer from another
//!   audit proof --list FILES.txt --r 4
//!       the solver's answer against every turn of this checker's lists, with the solver's own
//!       worths one tick shallower: for depths and positions `worth` is too slow for
//!   audit inside --list FILES.txt --r 5 [--least 3] [--draws 4] [--noshots 1]
//!       what a solve saves on its way (`grow3 --store`): of each depth --draws of them solved again
//!       from nothing, and up to 4 ticks their turns against every turn of the other's
//!   audit shelf --list FILES.txt --r 4 [--least 3]
//!       solved with a store that holds a part of what the solve itself comes by: the same worth, and
//!       turns that hold it
//!   audit ready --list FILES.txt --r 3 [--more 1] [--hold 0]
//!       waits made longer or shorter at random: is more ready never worse, and do the turns found
//!       where a fighter is less ready hold as much where it is more ready. --more 1: by a pad, and also with
//!       frost of its own in the air, a longer power-up and, where nobody can die, more hp missing;
//!       --hold 0: the worths only; --more 2: also where someone can die, which must break it
//!   audit held --list FILES.txt --ats FILE --r 7 --store solved.store [--proof 5]
//!       what the store a bot plays from has for these positions, a line each
//!   audit insides --list FILES.txt --at GAME:TICK --r 5 [--least 2]
//!       every position the solve comes by with its worth, as `grow3 --situations` reads them
//!   audit punish --list FILES.txt --r 3 [--maxdist 6] [--sure 1]
//!       what the turns really played lose to the best mix that is found, and to the best mix that takes most
//!       from an opponent that errs: a line of JSON for each fighter. --sure 1: that one against EVERY turn, as raw
//!   audit moves --list FILES.txt --r 4 [--state FILE.jsonl] [--kept 0.5]
//!       what each move gives up as `grow3 --values` says it, and against the best answer that punishes it most;
//!       --kept 0.5: only the moves that give up no more than that
//!   audit price --list FILES.txt --r 4 [--kept 0.5]
//!       seconds for the worth, the numbers of `--values`, and what each move gives up at least with any attack
//!   audit known --list FILES.txt --r 3 --state FILE.jsonl --n LINES
//!       what the lookup says for sure (`marshal::laidon::known`): moves that are out, safe turns, the least and the
//!       most a position is worth, each against exact answers for the very position
//!   audit leaves --list FILES.txt --r 1 --n THREADS --threads THREADS [--near 8]
//!       where a move can end and its shot leave from, for every two tiles of the first position's map
//!   audit bounds --list FILES.txt --r 2 --threads 1
//!       the solver's yes/no bounds against the engine
//!   audit kids --list FILES.txt --r 3
//!       pairs of turns the solver counts as one though their fingerprints differ: one worth?
//!   audit frost --list FILES.txt --r 3
//!       frost where the lists leave it out: random play with and without it comes to the same
//!   audit say --list FILES.txt --r 4 --budget 20
//!       the solver's worth from both seats, a line each: run two builds on one seed, then compare
//!   audit next --list FILES.txt --r 3
//!       what comes with an answer (`grow3 --next 1`): what each side is sure of in the positions the
//!       first turns lead to, and by which turns; and a shot more that crosses none of the tiles an
//!       answer stands on leaves the worth as it is
//!   audit gives --list FILES.txt --ats FILE --r 3 [--off t1,m2]
//!       lines GAME:TICK SEAT: what every move of that seat really gives up, a line each (seat, worth, then
//!       move:hp:its best turn); --off: without the other's (t) or its own (m) attack of that number
//!   audit sent --list FILES.txt --ats FILE --r 3
//!       lines GAME:TICK SEAT TURN ..: what each of these turns (packed) makes sure of against every reply
//!   audit turns --list FILES.txt --r 5
//!       a line for each list of turns the solver tries, to compare two builds on one seed
//!   audit kept --list FILES.txt --r 8
//!       the solver's lists as it keeps them by key, against the same made anew, with timers and tiles changed
//!   audit what ...: the positions a run would take
//!   audit dump ...: the same, whole, a line each, as `grow3 --situations` reads them
//!   audit die ...: whether someone can be killed within --r ticks if both play for it
//!   audit ice --list FILES.txt --r 4
//!       the solver's answer against every frost target (4 to 6 ticks), with its own worths after
//!   --state FILE: the position printed in FILE by SLAB WRONG or FOLD WRONG (give the list of its map, --n 1)
//!   --ats FILE: the positions of FILE (GAME:TICK a line); --show 1: name every position done
//!   --frosty 2: the same, and the only gun is the thrower's, ready in the last tick
//!   --frosty 1: guns and dashes are not ready and one fighter's frost is, which leaves lists short
//!       enough for 4 to 6 ticks
//!   --ready P: this share of positions has some timers set to 0 at random (richer lists)
//!   --at STEM:TICK: only that position
//!   --pick pads|power|zone|frost|blast|blast+shots|kill|touch|wall: only positions where that is close at hand
//!       (blast: frost going off within 3 ticks with its victim close by)
//!   --fire N: both fire for N ticks first, so that several shots of each are in the air
//!   --wide W: this checker tries targets up to W tiles away (60). A move that can end on several
//!     tiles needs one target that is right from all of them, which can be far: with 110 the same
//!     positions take some 20 times as long
//!   --high N: both fighters have lost 0 to N - 1 hp, so that a health pad heals them to the full
//!   --low N: both fighters have 1 to N hp, so that either or both can die in any tick
//!   --end N: the match ends on the clock within 1 to N ticks
//!   --ice N: N frosts more lie on the ground close to who they can hurt, and go off within the
//!       ticks solved
//!   --fuse N: frost thrown goes off after N ticks in place of the rules' 6, so that it does within
//!       a 4-tick solve (from 4 ticks on: with fewer to go neither solver throws any)
//!   --win W: a kill counts for W more than the hp it takes, a death against the one that dies the
//!       same, both in one tick for neither
//!   --limits 0: proof solves every position after one turn. Without it a turn far from good enough
//!     is only shown to get no more than would matter, which takes about half the time
//!   --peek R: the solver looks for an answer it already knows before it searches one from R
//!     ticks to go on (its default is 4), so that 3 shows it where the plain solver can follow
//!   --volleys R: the solver rules shots out in groups from R ticks to go on (its default is 6),
//!     and always tries to
//!   --wild P: this share of positions is made up from the real one: both fighters on random
//!       tiles near each other, timers, hp, power and stocked pads at random, its shots and
//!       frost kept
//!   --shove 1: a fighter that a push can kill, a pad on its way, shots of both about to land

mod plain;
#[allow(dead_code, unused_imports, clippy::all)]
#[path = "../../../../../target/audit/solver.rs"]
mod solver;

use plain::{cheb, lead, show, turned, Plain};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, ShoutIn, TargetIn};
use victris_engine::state::Area;
use victris_engine::{Engine, FState, State};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// What is close at hand in a position.
fn kinds(e: &Engine, s: &State) -> Vec<&'static str> {
    let f = &s.fighters;
    let near = |p: [i32; 2], d: i32| f.iter().any(|f| cheb(f.pos, p) <= d);
    let mut v = Vec::new();
    if e.map.pads.iter().zip(&s.pads).any(|(p, q)| near(p.pos, 4) && (q.available || q.respawn_tick - s.tick <= 3)) {
        v.push("pads");
    }
    if f.iter().any(|f| f.power_until > 0) {
        v.push("power");
    }
    if f.iter().any(|f| cheb(f.pos, e.map.center) + 3 > s.zone_radius) {
        v.push("zone");
    }
    if s.n_areas > 0 {
        v.push("frost");
    }
    // frost that goes off within 3 ticks with its victim close enough to be in it
    let hot = s.areas().iter().any(|a| a.explodes_tick <= s.tick + 3 && cheb(a.pos, f[1 - a.owner as usize].pos) <= 3);
    if hot {
        v.push("blast");
        if s.n_projectiles > 0 {
            v.push("blast+shots");
        }
    }
    let ice = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. }));
    if ice.is_some_and(|n| f.iter().any(|f| f.state == FState::Idle && f.cd_attack[n] == 0)) {
        v.push("ice");
    }
    if f.iter().any(|f| f.hp <= 18) {
        v.push("kill");
    }
    if cheb(f[0].pos, f[1].pos) <= 2 {
        v.push("touch");
    }
    if s.n_projectiles > 0 {
        v.push("shots in the air");
    }
    if f.iter().any(|f| f.state != FState::Idle) {
        v.push("busy");
    }
    if f.iter().any(|f| (0..8).any(|d| e.map.step_blocked(f.pos, d))) {
        v.push("wall");
    }
    v
}

/// `s` with both fighters somewhere else, and all that can differ about them at random.
fn wild(e: &Engine, s: &State, g: &mut Rng) -> State {
    let mut s = *s;
    let open = |p: [i32; 2]| p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && !e.map.is_wall(p);
    let a = loop {
        let c = s.fighters[g.below(2)].pos;
        let p = [c[0] + g.below(9) as i32 - 4, c[1] + g.below(9) as i32 - 4];
        if open(p) {
            break p;
        }
    };
    let b = loop {
        let p = [a[0] + g.below(9) as i32 - 4, a[1] + g.below(9) as i32 - 4];
        if open(p) && p != a {
            break p;
        }
    };
    let hps = [1, 4, 5, 6, 10, 12, 13, 14, 15, 18, 19, 24, 30, 60, 100, 118, 130];
    for (f, p) in s.fighters.iter_mut().zip([a, b]) {
        f.pos = p;
        f.hp = hps[g.below(hps.len())];
        f.state = FState::Idle;
        f.state_end = 0;
        for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack[..e.rules.attacks.len()]) {
            *c = [0, 0, 0, 1, 2, 5][g.below(6)];
        }
        f.cd_move = f.cd_move.min(3);
        f.power_until = if g.below(3) == 0 { s.tick + g.below(4) as i32 } else { victris_engine::state::NO_BUFF };
        f.ticks_outside = if cheb(p, e.map.center) > s.zone_radius { g.below(45) as i32 } else { 0 };
        if g.below(8) == 0 {
            f.state = if g.below(2) == 0 { FState::Stunned } else { FState::Recovering };
            f.state_end = s.tick + if f.state == FState::Stunned { g.below(3) as i32 } else { 0 };
        }
    }
    for q in &mut s.pads[..e.map.pads.len()] {
        q.available = g.below(2) == 0;
        if !q.available {
            q.respawn_tick = s.tick + 1 + g.below(4) as i32;
        }
    }
    s
}

/// `s` with `n` frosts more, each close to who it can hurt and going off within `r` ticks.
fn ice_some(e: &Engine, s: &mut State, n: usize, r: u32, g: &mut Rng) {
    let (attack, kind) = e.rules.attacks.iter().enumerate().find(|(_, a)| matches!(a.kind, AttackKind::Area { .. })).unwrap();
    let AttackKind::Area { radius, slow, .. } = kind.kind else { unreachable!() };
    for _ in 0..n.min(victris_engine::state::MAX_AREAS - 2 - (s.n_areas as usize).min(victris_engine::state::MAX_AREAS - 2)) {
        let owner = g.below(2);
        let you = s.fighters[1 - owner].pos;
        let pos = [you[0] + g.below(5) as i32 - 2, you[1] + g.below(5) as i32 - 2];
        if pos[0] < 0 || pos[1] < 0 || pos[0] >= e.map.w || pos[1] >= e.map.h || e.map.is_wall(pos) {
            continue;
        }
        let k = s.n_areas as usize;
        let explodes_tick = s.tick + g.below(r as usize) as i32;
        s.areas[k] = victris_engine::state::Area { id: s.next_projectile_id, owner: owner as u8, attack: attack as u8, pos, origin: s.fighters[owner].pos, launched_tick: explodes_tick - 6, explodes_tick, radius, damage: kind.damage, slow };
        s.areas[k].launched_tick = s.areas[k].launched_tick.min(s.tick - 1);
        s.n_areas += 1;
        s.next_projectile_id += 1;
    }
}

/// `s` moved in time, with all that is timed in it, to where the match has `left` ticks to go.
fn late(e: &Engine, s: &mut State, left: i32) {
    let by = e.rules.max_ticks - left - s.tick;
    s.tick += by;
    for f in &mut s.fighters {
        f.state_end += by;
        if f.power_until != victris_engine::state::NO_BUFF {
            f.power_until += by;
        }
    }
    for a in &mut s.areas[..s.n_areas as usize] {
        a.launched_tick += by;
        a.explodes_tick += by;
    }
    for p in &mut s.pads[..e.map.pads.len()] {
        p.respawn_tick += by;
    }
}

/// Both fighters fire for `ticks` ticks, wherever a shot can still matter, so that several shots of
/// each are in the air at once (in a game the gun has to load in between); some of them twice. The
/// timers are at random after that.
fn fire_some(e: &Engine, list: &dyn Fn(&Engine, &State, usize, u32) -> Vec<RawTurn>, s: &mut State, ticks: usize, g: &mut Rng) {
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
    for _ in 0..ticks {
        for f in &mut s.fighters {
            (f.cd_move, f.cd_dash) = (0, 99);
            f.cd_attack.fill(99);
            f.cd_attack[gun] = 0;
        }
        let turns = [0, 1].map(|i| {
            let l: Vec<RawTurn> = list(e, s, i, 5).into_iter().filter(|t| t.attack != AttackIn::None).collect();
            if l.is_empty() { RawTurn::IDLE } else { l[g.below(l.len())] }
        });
        let had = *s;
        e.step(s, &turns);
        if s.result.is_some() {
            *s = had;
            break;
        }
    }
    for i in 0..s.n_projectiles as usize {
        if g.below(3) == 0 && (s.n_projectiles as usize) < 8 {
            let mut p = s.projectiles[i];
            p.id = s.next_projectile_id;
            s.next_projectile_id += 1;
            s.projectiles[s.n_projectiles as usize] = p;
            s.n_projectiles += 1;
        }
    }
    for f in &mut s.fighters {
        for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack[..e.rules.attacks.len()]) {
            *c = [0, 0, 1, 2, 4, 6][g.below(6)];
        }
        f.cd_move = f.cd_move.min(2);
    }
}

/// A fighter a push can kill or nearly, a pad on the way it would be pushed, and shots of both about
/// to land: who dies on the way takes no pad, and what the pad would have given is not there.
fn shove(e: &Engine, s: &mut State, r: i32, g: &mut Rng) {
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
    let push = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. })).unwrap();
    let open = |p: [i32; 2]| p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && !e.map.is_wall(p);
    let dirs = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]];
    let v = g.below(2);
    let (pad, places) = loop {
        let pad = g.below(e.map.pads.len());
        let (p, d, k) = (e.map.pads[pad].pos, dirs[g.below(8)], 1 + g.below(3) as i32);
        let mut to = [[p[0] - k * d[0], p[1] - k * d[1]], [p[0] - (k + 1) * d[0], p[1] - (k + 1) * d[1]]];
        // (often one of them has a step to make first)
        if g.below(2) == 0 {
            let (z, d) = (g.below(2), dirs[g.below(8)]);
            to[z] = [to[z][0] + d[0], to[z][1] + d[1]];
        }
        if open(to[0]) && open(to[1]) && to[0] != to[1] {
            break (pad, to);
        }
    };
    // (nothing of the old shots stays behind: the solver's own tests compare whole states)
    s.projectiles.fill(victris_engine::state::EMPTY_PROJECTILE);
    s.n_projectiles = 0;
    let power = g.below(4);
    for f in &mut s.fighters {
        (f.hp, f.state, f.state_end) = (e.rules.max_hp, FState::Idle, 0);
    }
    for _ in 0..1 + g.below(3) {
        // each fires from a tile it could have come from, near where the other will be
        for (z, i) in [v, 1 - v].into_iter().enumerate() {
            for _ in 0..20 {
                let q = [places[z][0] + g.below(9) as i32 - 4, places[z][1] + g.below(9) as i32 - 4];
                if open(q) && q != places[1 - z] && q != s.fighters[1 - i].pos {
                    s.fighters[i].pos = q;
                    break;
                }
            }
            let f = &mut s.fighters[i];
            (f.cd_move, f.cd_dash) = (99, 99);
            f.cd_attack.fill(99);
            f.cd_attack[gun] = 0;
        }
        let turns = [0, 1].map(|i| {
            let z = (i != v) as usize;
            let aim = [places[1 - z][0] + g.below(3) as i32 - 1, places[1 - z][1] + g.below(3) as i32 - 1];
            if aim == s.fighters[i].pos || g.below(4) == 0 { RawTurn::IDLE } else { RawTurn { attack: AttackIn::Named { attack: gun as _, target: TargetIn::Tile(aim) }, ..RawTurn::IDLE } }
        });
        let had = *s;
        e.step(s, &turns);
        if s.result.is_some() {
            *s = had;
            break;
        }
    }
    for (z, i) in [v, 1 - v].into_iter().enumerate() {
        let f = &mut s.fighters[i];
        f.pos = places[z];
        f.hp = if z == 0 { 1 + g.below(8) as i32 } else { [1 + g.below(8), 1 + g.below(30), 100][g.below(3)] as i32 };
        (f.state, f.state_end, f.ticks_outside) = (FState::Idle, 0, 0);
        for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack[..e.rules.attacks.len()]) {
            *c = [0, 0, 1, 2, 4, 6][g.below(6)];
        }
        f.cd_move = f.cd_move.min(2);
        f.power_until = if power == z { s.tick + g.below(4) as i32 } else { victris_engine::state::NO_BUFF };
        if z == 1 && g.below(4) > 0 {
            f.cd_attack[push] = g.below(r as usize) as i32;
        }
    }
    s.pads[pad].available = g.below(2) == 0;
    if !s.pads[pad].available {
        s.pads[pad].respawn_tick = s.tick + 1 + g.below(r as usize) as i32;
    }
}

/// Frost of fighter `i` in the air, thrown up to a few ticks ago, near the other.
fn frost_near(e: &Engine, s: &mut State, i: usize, g: &mut Rng) {
    let Some((k, a)) = e.rules.attacks.iter().enumerate().find(|(_, a)| matches!(a.kind, AttackKind::Area { .. })) else { return };
    let AttackKind::Area { fuse, radius, slow, .. } = a.kind else { return };
    let (to, n) = (s.fighters[1 - i].pos, s.n_areas as usize);
    let pos = [to[0] + g.below(5) as i32 - 2, to[1] + g.below(5) as i32 - 2];
    if n >= s.areas.len() || pos[0] < 0 || pos[1] < 0 || pos[0] >= e.map.w || pos[1] >= e.map.h || e.map.is_wall(pos) {
        return;
    }
    let ago = g.below(fuse as usize) as i32;
    s.areas[n] = Area { id: s.next_projectile_id, owner: i as u8, attack: k as u8, pos, origin: s.fighters[i].pos, launched_tick: s.tick - 1 - ago, explodes_tick: s.tick - 1 - ago + fuse, radius, damage: a.damage, slow };
    s.next_projectile_id += 1;
    s.n_areas += 1;
}

/// Two fighters near a pad, some hp gone, power-ups running out, frost in the air: where more hp
/// missing, a longer power-up or a frost more could be worse if they ever are.
fn by_a_pad(e: &Engine, s: &mut State, r: i32, g: &mut Rng) {
    let open = |p: [i32; 2]| p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && !e.map.is_wall(p);
    let pad = g.below(e.map.pads.len());
    let p = e.map.pads[pad].pos;
    let mut at = || loop {
        let q = [p[0] + g.below(9) as i32 - 4, p[1] + g.below(9) as i32 - 4];
        if open(q) {
            break q;
        }
    };
    let places = loop {
        let two = [at(), at()];
        if two[0] != two[1] {
            break two;
        }
    };
    let before = [s.fighters[0].pos, s.fighters[1].pos];
    if cheb(before[0], p) > 5 || cheb(before[1], p) > 5 {
        (s.n_projectiles, s.n_areas) = (0, 0);
        (s.fighters[0].pos, s.fighters[1].pos) = (places[0], places[1]);
    }
    for f in &mut s.fighters {
        f.hp = e.rules.max_hp - [0, g.below(45), g.below(105)][g.below(3)] as i32;
        f.power_until = if g.below(3) == 0 { s.tick + g.below(r as usize + 1) as i32 } else { victris_engine::state::NO_BUFF };
    }
    for i in 0..2 {
        if g.below(3) == 0 {
            frost_near(e, s, i, g);
        }
    }
    s.pads[pad].available = g.below(2) == 0;
    if !s.pads[pad].available {
        s.pads[pad].respawn_tick = s.tick + 1 + g.below(r as usize) as i32;
    }
}

struct Spot {
    at: String,
    s: State,
    real: [RawTurn; 2],
}

fn describe(e: &Engine, s: &State) -> String {
    let f = |i: usize| {
        let f = &s.fighters[i];
        format!("[at {:?} hp {} {:?}{} cd move {} dash {} attacks {:?}{}]", f.pos, f.hp, f.state, if f.state == FState::Idle { String::new() } else { format!(" to {}", f.state_end) }, f.cd_move, f.cd_dash, &f.cd_attack[..e.rules.attacks.len()], if f.power_until > 0 { format!(" power to {}", f.power_until) } else { String::new() })
    };
    let shots: Vec<_> = s.projectiles().iter().map(|p| (p.owner, p.origin, p.target, p.traveled, p.bounces_left)).collect();
    format!("tick {} zone {} {} {} shots {:?} frost {:?}", s.tick, s.zone_radius, f(0), f(1), shots, s.areas().iter().map(|a| (a.owner, a.pos, a.explodes_tick)).collect::<Vec<_>>())
}

/// A position as Rust prints it (what the solver prints with SLAB WRONG or FOLD WRONG), put into `s`.
fn read_state(text: &str, s: &mut State) {
    fn all<'a>(t: &'a str, name: &str) -> Vec<&'a str> {
        t.split(&format!("{name} {{")).skip(1).map(|p| p.split('}').next().unwrap()).collect()
    }
    fn nums(t: &str, key: &str) -> Vec<i32> {
        let t = t.split(&format!("{key}: ")).nth(1).unwrap_or_else(|| panic!("no {key}"));
        let t = if let Some(l) = t.strip_prefix('[') { l.split(']').next().unwrap() } else { t.split([',', '}']).next().unwrap() };
        t.split(',').map(|n| n.trim().parse().unwrap()).collect()
    }
    let yes = |t: &str, key: &str| t.contains(&format!("{key}: true"));
    let body = &text[text.find("State {").expect("no State") + 7..];
    s.tick = nums(body, "tick")[0];
    for (f, t) in s.fighters.iter_mut().zip(all(body, "Fighter")) {
        f.pos = [nums(t, "pos")[0], nums(t, "pos")[1]];
        f.hp = nums(t, "hp")[0];
        f.state = if t.contains("state: Idle") { FState::Idle } else if t.contains("state: Stunned") { FState::Stunned } else { FState::Recovering };
        (f.state_end, f.cd_move, f.cd_dash, f.ticks_outside, f.power_until) = (nums(t, "state_end")[0], nums(t, "cd_move")[0], nums(t, "cd_dash")[0], nums(t, "ticks_outside")[0], nums(t, "power_until")[0]);
        for (c, v) in f.cd_attack.iter_mut().zip(nums(t, "cd_attack")) {
            *c = v;
        }
        (f.invulnerable, f.alive) = (yes(t, "invulnerable"), yes(t, "alive"));
    }
    s.n_projectiles = nums(body, "n_projectiles")[0] as _;
    for (p, t) in s.projectiles.iter_mut().zip(all(body, "Projectile")) {
        let two = |k: &str| [nums(t, k)[0], nums(t, k)[1]];
        (p.origin, p.target, p.pos, p.exact_pos) = (two("origin"), two("target"), two("pos"), two("exact_pos"));
        (p.id, p.owner, p.attack) = (nums(t, "id")[0] as _, nums(t, "owner")[0] as _, nums(t, "attack")[0] as _);
        (p.traveled, p.max_travel) = (nums(t, "traveled")[0] as _, nums(t, "max_travel")[0] as _);
        (p.speed, p.damage, p.bounces_left) = (nums(t, "speed")[0] as _, nums(t, "damage")[0] as _, nums(t, "bounces_left")[0] as _);
    }
    s.n_areas = nums(body, "n_areas")[0] as _;
    for (a, t) in s.areas.iter_mut().zip(all(body, "Area")) {
        (a.owner, a.attack, a.launched_tick, a.explodes_tick) = (nums(t, "owner")[0] as _, nums(t, "attack")[0] as _, nums(t, "launched_tick")[0], nums(t, "explodes_tick")[0]);
        (a.pos, a.origin) = ([nums(t, "pos")[0], nums(t, "pos")[1]], [nums(t, "origin")[0], nums(t, "origin")[1]]);
        (a.radius, a.damage, a.slow) = (nums(t, "radius")[0], nums(t, "damage")[0], nums(t, "slow")[0]);
    }
    for (p, t) in s.pads.iter_mut().zip(all(body, "Pad")) {
        (p.available, p.respawn_tick) = (yes(t, "available"), nums(t, "respawn_tick")[0]);
    }
    s.zone_radius = nums(body, "zone_radius")[0];
    s.result = None;
}

/// An answer (its worth to fighter 1 and both mixes) against EVERY turn the server takes, valid
/// or not: every pairing of move and dash, every attack, every target tile up to `far` tiles
/// outside the map, each played by the engine against each turn of the other's mix. No list,
/// nothing told apart, nothing left out. What is left after the first tick is worth what
/// `Plain` says. Returns the turns that do better, and how many were played.
fn every(e: &'static Engine, desk: &solver::Desk, p: &mut Plain<'static>, s: &State, r: u32, (v, xs, ys): (f64, &[(RawTurn, f32)], &[(RawTurn, f32)]), far: i32) -> (Vec<String>, u64) {
    let here = lead(s);
    let bound = [e.map.w.max(e.map.h) + far, -far];
    let mut bad = Vec::new();
    let mut played = 0u64;
    for who in 0..2 {
        let against = if who == 0 { ys } else { xs };
        let sum: f64 = against.iter().map(|k| k.1 as f64).sum();
        let mut best: Option<(f64, RawTurn)> = None;
        let mut play = |t: RawTurn, p: &mut Plain<'static>| {
            let mut w = 0.0;
            for (o, pr) in against {
                let mut st = *s;
                e.step(&mut st, &if who == 0 { [t, *o] } else { [*o, t] });
                w += *pr as f64 / sum * ((lead(&st) - here) as f64 + if r > 1 { p.worth(&st, r - 1) } else { 0.0 });
            }
            played += against.len() as u64;
            let w = if who == 0 { w } else { -w };
            if best.is_none_or(|b| w > b.0) {
                best = Some((w, t));
            }
        };
        let dirs = || [DirIn::None, DirIn::Bad].into_iter().chain((0..8).map(DirIn::Dir));
        for mv in dirs() {
            for dash in dirs() {
                let m = RawTurn { mv, dash, ..RawTurn::IDLE };
                for shout in [ShoutIn::None, ShoutIn::Bad, ShoutIn::Text { chars: 5 }, ShoutIn::Text { chars: 500 }] {
                    play(RawTurn { shout, ..m }, p);
                }
                play(RawTurn { attack: AttackIn::Unknown, ..m }, p);
                // a turn with one part that is refused is the rest of it: those with targets on
                // and around the map only
                let odd = mv == DirIn::Bad || dash == DirIn::Bad || (mv != DirIn::None && dash != DirIn::None);
                for attack in 0..e.rules.attacks.len() as u8 {
                    for target in [TargetIn::Missing, TargetIn::Bad] {
                        play(RawTurn { attack: AttackIn::Named { attack, target }, ..m }, p);
                    }
                    if e.rules.attacks[attack as usize].is_burst() {
                        continue;
                    }
                    let (hi, lo) = if odd || attack as usize == p.arms.frost { (e.map.w.max(e.map.h), -1) } else { (bound[0], bound[1]) };
                    for y in lo..=hi {
                        for x in lo..=hi {
                            play(m.with_attack(attack, [x, y]), p);
                        }
                    }
                }
            }
        }
        let (w, t) = best.unwrap();
        let has = if who == 0 { v } else { -v };
        if w > has + 2e-3 {
            let listed = solver::audit_turns(e, s, who, r).contains(&t);
            let mut out = format!("fighter {}: {} gives {w:.4}, the answer says {has:.4} (on the solver's list as such: {listed})", who + 1, show(e, &t));
            for (o, pr) in against {
                let mut st = *s;
                e.step(&mut st, &if who == 0 { [t, *o] } else { [*o, t] });
                let left = if r > 1 { p.worth(&st, r - 1) } else { 0.0 };
                let own = if r > 1 { solver::audit_value(desk, &solver::audit_shelves(14), &st, 0, r - 1).0 } else { 0.0 };
                out += &format!("\n      v {} ({pr:.3}): {} this tick, {left:.4} left (the solver says {own:.4})", show(e, o), lead(&st) - here);
                if r == 2 && (left - own).abs() > 1e-3 {
                    // one of the two is wrong about a last tick: the engine alone settles which
                    let a = solver::audit_value(desk, &solver::audit_shelves(14), &st, 0, 1);
                    let b = p.solve(&st, 1, [&[], &[]]);
                    let used = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-9).map(|(t, p)| (*t, *p as f32)).collect::<Vec<_>>();
                    let (bx, by) = (used(&b.rows, &b.x), used(&b.cols, &b.y));
                    out += &format!("\n        {}", describe(e, &st));
                    for (n, (v, x, y)) in [("solver", (a.0, &a.1, &a.2)), ("plain", (b.v, &bx, &by))] {
                        let l = |l: &[(RawTurn, f32)]| l.iter().map(|q| format!("{} {:.3}", show(e, &q.0), q.1)).collect::<Vec<_>>().join("; ");
                        out += &format!("\n        {n} {v:.4}: 1 {} | 2 {} | every turn against it: {}", l(x), l(y), every(e, desk, p, &st, 1, (v, x, y), 20).0.join("; "));
                    }
                }
            }
            bad.push(out);
        } else if w < has - 2e-3 {
            // its own mix would hold less than it says
            bad.push(format!("fighter {}: nothing gets more than {w:.4}, the answer says {has:.4}", who + 1));
        }
    }
    (bad, played)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_default();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let num = |n: &str, d: f64| opt(n).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
    let r = num("--r", 2.0) as u32;
    let maxdist = num("--maxdist", 6.0) as i32;
    let threads = num("--threads", 4.0) as usize;
    let seed = num("--seed", 1.0) as u64;
    let wide = num("--wide", 60.0) as i32;
    let ready = num("--ready", 0.0);
    let frosty = num("--frosty", 0.0) as u32;
    // --ats FILE: these positions (GAME:TICK a line), one after the other
    let ats: Option<Vec<(String, i32)>> = opt("--ats").map(|f| std::fs::read_to_string(f).unwrap().lines().filter_map(|l| l.split_whitespace().next()?.split_once(':').map(|(a, b)| (a.to_string(), b.parse().unwrap()))).collect());
    // proof: seconds the solver gets for one position (its proof gets four times as long)
    let budget = num("--budget", 1e9);
    let by_solver = num("--by-solver", 0.0) > 0.0;
    let show_each = num("--show", 0.0) > 0.0;
    let cap = num("--cap", 1e18) as u64;
    // no new position is begun after this long
    let secs = num("--secs", 1e18);
    let n = num("--n", if secs < 1e18 { 1e12 } else { 200.0 }) as usize;
    let wilds = num("--wild", 0.0);
    let fire = num("--fire", 0.0) as usize;
    let low = num("--low", 0.0) as usize;
    let high = num("--high", 0.0) as usize;
    let end = num("--end", 0.0) as usize;
    let ice = num("--ice", 0.0) as usize;
    let fuse = num("--fuse", 0.0) as i32;
    let shoved = num("--shove", 0.0) > 0.0;
    let (least, draws) = (num("--least", 3.0) as u32, num("--draws", 4.0) as usize);
    let bare = num("--noshots", 0.0) > 0.0;
    // proof: 0: every position after one turn is solved, none only held to so much
    let limits = num("--limits", 1.0) > 0.0;
    let win = num("--win", 0.0) as i32;
    plain::WIN.store(win, Relaxed);
    solver::audit_win(win);
    // held: the store looked into, and up to how many ticks its turns are played out
    let held = opt("--store").map(|p| solver::audit_open(&p));
    let proof = num("--proof", 0.0) as u32;
    let pick = opt("--pick");
    let far = num("--far", 50.0) as i32;
    let each = num("--each", 1.0) as usize;
    let quiet = num("--quiet", 0.0) > 0.0;
    solver::audit_best(num("--best", 1.0) > 0.0);
    let folds = num("--folds", 0.0) > 0.0;
    solver::audit_fold(folds);
    solver::audit_slab(num("--slabs", 0.0) > 0.0);
    if let Some(r) = opt("--peek") {
        solver::audit_peek(r.parse().unwrap());
    }
    if let Some(r) = opt("--volleys") {
        solver::audit_volleys(r.parse().unwrap());
    }
    let files: Vec<String> = std::fs::read_to_string(opt("--list").expect("--list FILES.txt")).unwrap().lines().map(str::to_string).filter(|l| !l.is_empty()).collect();
    let only: Option<(String, i32)> = opt("--at").and_then(|v| v.split_once(':').map(|(a, b)| (a.to_string(), b.parse().unwrap())));
    let shelves = solver::audit_shelves(20);
    // --job J: only draw J of this seed (with the same --wild, --each, --pick, --maxdist); a
    // worth that differs is then shown answer by answer, with the position for grow3 --situations
    let job = opt("--job").and_then(|v| v.parse::<usize>().ok());
    let n = job.map_or(n, |j| j + 1);
    let next = AtomicUsize::new(job.unwrap_or(0));
    let tally: Mutex<std::collections::BTreeMap<String, u64>> = Default::default();
    let count = |k: &str, v: u64| *tally.lock().unwrap().entry(k.to_string()).or_default() += v;
    let keyed: Mutex<HashMap<(u128, u32), (f64, String)>> = Default::default();
    let t0 = std::time::Instant::now();
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                // one a map, with its tables of flights
                let mut kept: HashMap<usize, Plain<'static>> = HashMap::new();
                let mut firsts: HashMap<usize, HashMap<u128, (Vec<RawTurn>, State, u32)>> = HashMap::new();
                loop {
                let j = next.fetch_add(1, Relaxed);
                if j >= ats.as_ref().map_or(n, |l| l.len().min(n)) || (only.is_some() && j > 0) || t0.elapsed().as_secs_f64() > secs {
                    break;
                }
                let mut g = Rng(seed.wrapping_mul(1_000_003).wrapping_add(j as u64));
                let only = ats.as_ref().map(|l| l[j].clone()).or(only.clone());
                let path = match &only {
                    Some((stem, _)) => files.iter().find(|f| f.contains(stem.as_str())).expect("no such game").clone(),
                    None => files[g.below(files.len())].clone(),
                };
                let text = match std::fs::read(&path) {
                    Ok(b) if b.starts_with(&[0x1f, 0x8b]) => panic!("gunzip {path} first"),
                    Ok(b) => String::from_utf8(b).unwrap(),
                    Err(_) => continue,
                };
                let Ok(mut game) = parse_replay(&text) else { continue };
                let stem = std::path::Path::new(&path).file_stem().unwrap().to_string_lossy().to_string();
                let played = game.engine.clone();
                if fuse > 0 {
                    for a in &mut game.engine.rules.attacks {
                        if let AttackKind::Area { fuse: f, .. } = &mut a.kind {
                            *f = fuse;
                        }
                    }
                    game.engine.rules.hash += &format!(" fuse {fuse}");
                }
                let desk = solver::audit_desk(&game.engine);
                let e = desk.e;
                let mut s = e.new_match(game.seed);
                let mut spots = Vec::new();
                for t in &game.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let near = cheb(s.fighters[0].pos, s.fighters[1].pos) <= maxdist;
                    if only.as_ref().map_or(near && pick.as_ref().is_none_or(|p| kinds(e, &s).contains(&p.as_str())), |o| o.1 == s.tick) {
                        spots.push(Spot { at: format!("{stem}:{}", s.tick), s, real: t.turns });
                    }
                    played.step(&mut s, &t.turns);
                }
                if spots.is_empty() {
                    continue;
                }
                // a few positions of each game
                for _ in 0..each.min(spots.len()) {
                let k = g.below(spots.len());
                let mut q = spots.swap_remove(k);
                if (g.below(1000) as f64) < ready * 1000.0 {
                    for f in &mut q.s.fighters {
                        if f.state == FState::Idle {
                            for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(&mut f.cd_attack) {
                                if g.below(2) == 0 {
                                    *c = 0;
                                }
                            }
                        }
                    }
                    q.at += " (timers changed)";
                }
                if shoved {
                    shove(e, &mut q.s, r as i32, &mut g);
                    q.at += &format!(" (made up: shove, seed {seed} job {j})");
                }
                if frosty > 0 {
                    let x = g.below(2);
                    let guns = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
                    let ice = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. })).unwrap();
                    for (i, f) in q.s.fighters.iter_mut().enumerate() {
                        f.cd_dash = f.cd_dash.max(r as i32);
                        f.cd_attack[guns] = if frosty == 1 { f.cd_attack[guns].max(1 + g.below(r as usize) as i32) } else if i == x { r as i32 - 1 } else { r as i32 };
                        f.cd_attack[ice] = if i == x { 0 } else { r as i32 };
                        f.cd_move = 0;
                    }
                    q.at += &format!(" (timers changed, seed {seed} job {j})");
                }
                if (g.below(1000) as f64) < wilds * 1000.0 {
                    q.s = wild(e, &q.s, &mut g);
                    q.at += &format!(" (made up, seed {seed} job {j})");
                }
                if low > 0 {
                    for f in &mut q.s.fighters {
                        f.hp = 1 + g.below(low) as i32;
                    }
                    q.at += &format!(" (made up: low, seed {seed} job {j})");
                }
                if high > 0 {
                    for f in &mut q.s.fighters {
                        f.hp = e.rules.max_hp - g.below(high) as i32;
                    }
                    q.at += &format!(" (made up: high, seed {seed} job {j})");
                }
                if ice > 0 {
                    ice_some(e, &mut q.s, ice, r, &mut g);
                    q.at += &format!(" (made up: frost, seed {seed} job {j})");
                }
                if end > 0 {
                    late(e, &mut q.s, 1 + g.below(end) as i32);
                    q.at += &format!(" (made up: late, seed {seed} job {j})");
                }
                if fire > 0 {
                    fire_some(e, &solver::audit_turns, &mut q.s, fire, &mut g);
                    q.at += &format!(" (made up: fired, seed {seed} job {j})");
                }
                if bare {
                    q.s.projectiles.fill(victris_engine::state::EMPTY_PROJECTILE);
                    q.s.n_projectiles = 0;
                    q.at += " (made up: no shots)";
                }
                if let Some(f) = opt("--state") {
                    let text = std::fs::read_to_string(f).unwrap();
                    if text.starts_with('{') {
                        // (lines for `grow3 --situations`, all of the list's map: one a job)
                        let v: serde_json::Value = serde_json::from_str(text.lines().nth(j % text.lines().count()).unwrap()).unwrap();
                        q.s = marshal::situation::from_json(e, &v["state"]).expect("not a position of this map");
                    } else {
                        read_state(&text, &mut q.s);
                    }
                    q.at = "from a file (made up)".into();
                }
                let first = firsts.entry(e as *const Engine as usize).or_default();
                let p = kept.entry(e as *const Engine as usize).or_insert_with(|| {
                    let mut p = Plain::new(e, wide);
                    p.ticks = p.ticks.max(r as usize);
                    p
                });
                p.clear();
                p.cap = cap;
                // counted by map, and real positions apart from others
                let set = format!("{} r{r} {}", e.map.name, if q.at.contains("made up") { "made up" } else if q.at.contains("changed") { "timers changed" } else { "real" });
                match mode.as_str() {
                    "worth" | "real" => {
                        let more: [&[RawTurn]; 2] = if mode == "real" { [&q.real[..1], &q.real[1..]] } else { [&[], &[]] };
                        let t = std::time::Instant::now();
                        let a = p.solve(&q.s, r, more);
                        if p.over {
                            count("too big", 1);
                            continue;
                        }
                        let mine = t.elapsed().as_secs_f64();
                        let (v, xs, ys) = solver::audit_value(&desk, &shelves, &q.s, 0, r);
                        count("positions", 1);
                        count("  someone dies in some line", (p.deaths[0] > 0) as u64);
                        count("  both die in one tick in some line", (p.deaths[1] > 0) as u64);
                        count("unproved", p.unproved);
                        count("unproved by more than 1/1000 hp", (p.worst > 1e-3) as u64);
                        for k in kinds(e, &q.s) {
                            count(&format!("  with {k}"), 1);
                            if (v - a.v).abs() > 1e-3 {
                                count(&format!("  DIFFERENT with {k}"), 1);
                            }
                        }
                        count("plain ms", (mine * 1e3) as u64);
                        if (v - a.v).abs() <= 1e-3 {
                            count("same", 1);
                            count(&format!("{set}: same"), 1);
                            if show_each {
                                println!("same r{r} {} {} {} ms: {}", q.at, e.map.name, (mine * 1e3) as u64, kinds(e, &q.s).join(", "));
                            }
                            continue;
                        }
                        count("DIFFERENT", 1);
                        count(&format!("{set}: DIFFERENT"), 1);
                        count("gap in 1/1000 hp", ((v - a.v).abs() * 1000.0) as u64);
                        // is it the list, or something the solver remembered from elsewhere?
                        let fresh = solver::audit_value(&desk, &solver::audit_shelves(16), &q.s, 0, r).0;
                        if (fresh - v).abs() > 1e-3 {
                            count("DIFFERENT, and other again with nothing remembered", 1);
                        }
                        if quiet {
                            continue;
                        }
                        // what the solver's mixes really give up against the whole lists
                        let mut out = format!("DIFF r{r} {} {}: solver {v:.4} (nothing remembered {fresh:.4}) plain {:.4}\n  {}\n", q.at, e.map.name, a.v, describe(e, &q.s));
                        if job.is_some() {
                            // (a line for the solver's --situations)
                            let mut state = String::new();
                            e.state_json(&q.s, &mut state);
                            out += &format!("{{\"g\":\"seed{seed}job{j}\",\"map\":\"{}\",\"x\":0,\"state\":{state}}}\n", e.map.name);
                        }
                        let here = lead(&q.s);
                        for (who, l, against) in [(0usize, &a.rows, &ys), (1, &a.cols, &xs)] {
                            let sum: f64 = against.iter().map(|k| k.1 as f64).sum();
                            let mut best: Option<(f64, RawTurn)> = None;
                            for t in l {
                                let mut w = 0.0;
                                for (o, pr) in against {
                                    let st = if who == 0 { p.step(&q.s, *t, *o) } else { p.step(&q.s, *o, *t) };
                                    w += *pr as f64 / sum * ((lead(&st) - here) as f64 + p.worth(&st, r - 1));
                                }
                                let better = best.is_none_or(|b| if who == 0 { w > b.0 } else { w < b.0 });
                                if better {
                                    best = Some((w, *t));
                                }
                            }
                            if let Some((w, t)) = best {
                                out += &format!("  fighter {} best v the solver's mix: {} gives {w:.4}; it can fire from {:?}\n", who + 1, show(e, &t), p.launches(&q.s, who, RawTurn { attack: AttackIn::None, ..t }));
                                if opt("--at").is_some() || job.is_some() {
                                    // answer by answer, beside the solver's own turns of the same move
                                    let same: Vec<RawTurn> = solver::audit_turns(e, &q.s, who, r).into_iter().filter(|o| o.mv == t.mv && o.dash == t.dash).collect();
                                    for (o, pr) in against {
                                        let mut play = |t: RawTurn| {
                                            let st = if who == 0 { p.step(&q.s, t, *o) } else { p.step(&q.s, *o, t) };
                                            ((lead(&st) - here) as f64 + p.worth(&st, r - 1), st.fighters[who].pos)
                                        };
                                        let (g, at) = play(t);
                                        let l: Vec<f64> = same.iter().map(|o| play(*o).0).collect();
                                        out += &format!("      v {} ({:.3}): {g:.3}, ending on {at:?}; the solver's own turns with this move: {:.3} to {:.3}\n", show(e, o), pr, l.iter().copied().fold(f64::INFINITY, f64::min), l.iter().copied().fold(f64::NEG_INFINITY, f64::max));
                                    }
                                    let mean = |t: &RawTurn, p: &mut Plain<'static>| against.iter().map(|(o, pr)| { let st = if who == 0 { p.step(&q.s, *t, *o) } else { p.step(&q.s, *o, *t) }; *pr as f64 / sum * ((lead(&st) - here) as f64 + p.worth(&st, r - 1)) }).sum::<f64>();
                                    let l: Vec<(f64, RawTurn)> = same.iter().map(|t| (mean(t, p), *t)).collect();
                                    if let Some(b) = l.iter().copied().reduce(|a, b| if (b.0 > a.0) == (who == 0) { b } else { a }) {
                                        out += &format!("      the best of those {}: {} gives {:.4}\n", l.len(), show(e, &b.1), b.0);
                                    }
                                }
                            }
                        }
                        let mixes = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-6).map(|(t, p)| format!("{} {:.3}", show(e, t), p)).collect::<Vec<_>>().join("; ");
                        let theirs = |l: &[(RawTurn, f32)]| l.iter().map(|q| format!("{} {:.3}", show(e, &q.0), q.1)).collect::<Vec<_>>().join("; ");
                        out += &format!("  plain 1: {}\n  plain 2: {}\n  solver 1: {}\n  solver 2: {}", mixes(&a.rows, &a.x), mixes(&a.cols, &a.y), theirs(&xs), theirs(&ys));
                        // the shallowest position on the way where the two differ
                        let (mut at, mut d, mut a, mut sol, mut path) = (q.s, r, a, (xs, ys), Vec::new());
                        while d > 1 {
                            let used = |l: &[RawTurn], x: &[f64], o: &[(RawTurn, f32)]| -> Vec<RawTurn> {
                                let mut v: Vec<RawTurn> = o.iter().map(|k| k.0).collect();
                                v.extend(l.iter().zip(x).filter(|k| *k.1 > 1e-9).map(|k| *k.0));
                                v
                            };
                            let mut found = None;
                            'all: for t in used(&a.rows, &a.x, &sol.0) {
                                for o in used(&a.cols, &a.y, &sol.1) {
                                    let st = p.step(&at, t, o);
                                    if st.result.is_some() {
                                        continue;
                                    }
                                    let mine = p.worth(&st, d - 1);
                                    let w = solver::audit_value(&desk, &solver::audit_shelves(14), &st, 0, d - 1);
                                    if (w.0 - mine).abs() > 1e-3 {
                                        found = Some((st, t, o, w, mine));
                                        break 'all;
                                    }
                                }
                            }
                            let Some((st, t, o, w, mine)) = found else { break };
                            path.push(format!("{} / {}", show(e, &t), show(e, &o)));
                            at = st;
                            d -= 1;
                            a = p.solve(&at, d, [&[], &[]]);
                            out += &format!("\n  UNDER IT after {}: r{d} solver {:.4} plain {mine:.4}: {}", path.join(", "), w.0, describe(e, &at));
                            sol = (w.1, w.2);
                        }
                        if d < r {
                            let here = lead(&at);
                            for (who, l, against) in [(0usize, &a.rows, &sol.1), (1, &a.cols, &sol.0)] {
                                let mut best: Option<(f64, RawTurn)> = None;
                                for t in l {
                                    let mut w = 0.0;
                                    for (o, pr) in against {
                                        let st = if who == 0 { p.step(&at, *t, *o) } else { p.step(&at, *o, *t) };
                                        w += *pr as f64 * ((lead(&st) - here) as f64 + p.worth(&st, d - 1));
                                    }
                                    if best.is_none_or(|b| if who == 0 { w > b.0 } else { w < b.0 }) {
                                        best = Some((w, *t));
                                    }
                                }
                                if let Some((w, t)) = best {
                                    out += &format!("\n    fighter {} best there v the solver's mix: {} gives {w:.4}; it can fire from {:?}; on the solver's list: {}", who + 1, show(e, &t), p.launches(&at, who, RawTurn { attack: AttackIn::None, ..t }), solver::audit_turns(e, &at, who, d).contains(&t));
                                }
                            }
                        }
                        println!("{out}");
                    }
                    "lists" => {
                        count("positions", 1);
                        let mut out = String::new();
                        for i in 0..2 {
                            let all = p.turns(&q.s, i, r);
                            let had = solver::audit_turns(e, &q.s, i, r);
                            for m in p.moves(&q.s, i) {
                                let sites = p.launches(&q.s, i, m);
                                let aim = |t: &RawTurn| match t.attack {
                                    AttackIn::Named { attack, target: TargetIn::Tile(q) } if attack as usize == p.arms.gun && t.mv == m.mv && t.dash == m.dash => Some(q),
                                    _ => None,
                                };
                                let a: Vec<_> = all.iter().filter_map(aim).collect();
                                let b: Vec<_> = had.iter().filter_map(aim).collect();
                                let mine: std::collections::HashSet<u64> = b.iter().map(|t| p.sign(&q.s, i, &sites, *t, r)).collect();
                                for t in a {
                                    let g = p.sign(&q.s, i, &sites, t, r);
                                    count("shots", 1);
                                    if mine.contains(&g) {
                                        continue;
                                    }
                                    let set = p.hits(&q.s, i, &sites, t, r);
                                    let under = b.iter().any(|o| {
                                        let w = p.hits(&q.s, i, &sites, *o, r);
                                        set.iter().all(|k| w.contains(k))
                                    });
                                    if under {
                                        count("shots another one covers", 1);
                                    } else {
                                        count(if sites.len() > 1 { "SHOTS MISSING, more than one tile to fire from" } else { "SHOTS MISSING, one tile to fire from" }, 1);
                                        if out.is_empty() {
                                            out = format!("MISSING r{r} {} fighter {}: {} from {:?}: {}", q.at, i + 1, show(e, &m.with_attack(p.arms.gun as u8, t)), sites, describe(e, &q.s));
                                        }
                                    }
                                }
                                let bare = |t: &&RawTurn| t.mv == m.mv && t.dash == m.dash && !matches!(t.attack, AttackIn::Named { target: TargetIn::Tile(_), .. });
                                for t in all.iter().filter(bare) {
                                    // a repulsor that can touch nobody is its move alone
                                    if !had.contains(t) && !p.idle_burst(&q.s, i, *t) {
                                        count("OTHER TURNS MISSING", 1);
                                        out += &format!("\nMISSING r{r} {} fighter {}: {}: {}", q.at, i + 1, show(e, t), describe(e, &q.s));
                                    }
                                }
                            }
                        }
                        if !out.is_empty() {
                            count("positions with a turn missing", 1);
                            if !quiet {
                                println!("{out}");
                            }
                        }
                    }
                    "keys" => {
                        // the position itself in its 8 pictures, and positions one or two random ticks on
                        let mut l: Vec<(String, State)> = (0..8).filter_map(|t| turned(e, &q.s, t).map(|s| (format!("{} picture {t}", q.at), s))).collect();
                        for w in 0..24 {
                            let mut s = q.s;
                            for _ in 0..1 + w % 2 {
                                if s.result.is_none() {
                                    let (a, b) = (p.turns(&s, 0, r + 1), p.turns(&s, 1, r + 1));
                                    let t = [a[g.below(a.len())], b[g.below(b.len())]];
                                    e.step(&mut s, &t);
                                }
                            }
                            if s.result.is_none() {
                                l.push((format!("{} walk {w} (seed {seed} job {j})", q.at), s));
                                if let Some(m) = turned(e, &s, 1 + g.below(7)) {
                                    l.push((format!("{} walk {w} turned (seed {seed} job {j})", q.at), m));
                                }
                            }
                        }
                        for (name, s) in l {
                            p.clear();
                            // (--by-solver 1, for depths this checker is too slow for: the solver's worth,
                            // which looks nothing up at this depth, only below it)
                            let v = if by_solver {
                                match solver::audit_value_in(&desk, &shelves, &s, 0, r, budget) {
                                    Some(k) => k.0,
                                    None => continue,
                                }
                            } else {
                                p.worth(&s, r)
                            };
                            if p.over {
                                continue;
                            }
                            for x in 0..2 {
                                let v = if x == 0 { v } else { -v };
                                let k = solver::audit_key(&desk, &s, x, r);
                                let had = keyed.lock().unwrap().get(&(k, r)).cloned();
                                match had {
                                    None => {
                                        keyed.lock().unwrap().insert((k, r), (v, format!("{name} fighter {} on {}: {}", x + 1, e.map.name, describe(e, &s))));
                                        count("keys", 1);
                                    }
                                    Some((w, first)) => {
                                        if (v - w).abs() <= 1e-3 {
                                            count("met again, same worth", 1);
                                            count(&format!("{set}: met again, same worth"), 1);
                                        } else {
                                            count("ONE KEY, TWO WORTHS", 1);
                                            count(&format!("{set}: ONE KEY, TWO WORTHS"), 1);
                                            if !quiet {
                                                // (what the solver itself says of each, with nothing remembered)
                                                let own = solver::audit_value(&desk, &solver::audit_shelves(16), &s, 0, r);
                                                println!("  every turn against the solver's: {}", every(e, &desk, p, &s, r, (own.0, &own.1, &own.2), 20).0.join("; "));
                                                let a = p.solve(&s, r, [&[], &[]]);
                                                let mix = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-6).map(|(t, p)| format!("{} {:.3}", show(e, t), p)).collect::<Vec<_>>().join("; ");
                                                println!("  the second: solver {:.4}, plain 1: {}, plain 2: {}", own.0, mix(&a.rows, &a.x), mix(&a.cols, &a.y));
                                                if let Some(m) = (1..8).filter_map(|t| turned(e, &s, t)).find(|m| describe(e, m) == first.split_once(": ").unwrap().1) {
                                                    let own = solver::audit_value(&desk, &solver::audit_shelves(16), &m, 0, r);
                                                    println!("  every turn against the solver's: {}", every(e, &desk, p, &m, r, (own.0, &own.1, &own.2), 20).0.join("; "));
                                                    let a = p.solve(&m, r, [&[], &[]]);
                                                    let pairs = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-9).map(|(t, p)| (*t, *p as f32)).collect::<Vec<_>>();
                                                    println!("  every turn against plain's: {:?}", every(e, &desk, p, &m, r, (a.v, &pairs(&a.rows, &a.x), &pairs(&a.cols, &a.y)), 20));
                                                    println!("  the first: solver {:.4}, plain {:.4} 1: {}, plain 2: {}", own.0, a.v, mix(&a.rows, &a.x), mix(&a.cols, &a.y));
                                                }
                                                println!("KEY r{r}: {w:.4} {first}\n     v {v:.4} {name} fighter {} on {}: {}", x + 1, e.map.name, describe(e, &s));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    "raw" => {
                        // (--mine 1: this checker's own answer instead, which tests what `Plain` leaves out)
                        let (v, xs, ys) = if num("--mine", 0.0) > 0.0 {
                            let a = p.solve(&q.s, r, [&[], &[]]);
                            let used = |l: &[RawTurn], x: &[f64]| l.iter().zip(x).filter(|q| *q.1 > 1e-9).map(|(t, p)| (*t, *p as f32)).collect::<Vec<_>>();
                            (a.v, used(&a.rows, &a.x), used(&a.cols, &a.y))
                        } else {
                            solver::audit_value(&desk, &shelves, &q.s, 0, r)
                        };
                        let (bad, played) = every(e, &desk, p, &q.s, r, (v, &xs, &ys), far);
                        // (past --cap the worths under it are not worths)
                        if p.over {
                            count("too big", 1);
                            continue;
                        }
                        count("turns played by the engine", played);
                        for k in kinds(e, &q.s) {
                            count(&format!("  with {k}"), 1);
                        }
                        if bad.is_empty() {
                            count(&format!("{set}: no turn does better"), 1);
                            // (these take a minute or more each: shown as they come)
                            if r > 2 || far > 500 {
                                println!("ok raw r{r} {} {}: {played} turns, targets up to {far} tiles outside the map", q.at, e.map.name);
                            }
                        } else {
                            count(&format!("{set}: A TURN DOES BETTER"), 1);
                            println!("DIFF raw r{r} {} {}: {}\n  {}", q.at, e.map.name, bad.join("; "), describe(e, &q.s));
                        }
                    }
                    "punish" => {
                        // of the best mixes one has, some take more from an opponent that errs: what the turns
                        // really played lose to the mix that is found and to the one that takes most from slips
                        // spread evenly over the moves, a line of JSON for each fighter that played them
                        for x in 0..2 {
                            let moves: Vec<RawTurn> = std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)).collect();
                            let f = &q.s.fighters[x];
                            let can: Vec<RawTurn> = moves.iter().enumerate().filter(|(m, _)| *m == 0 || if *m < 9 { f.cd_move <= 0 } else { f.cd_dash <= 0 }).map(|m| *m.1).collect();
                            let errs: Vec<(RawTurn, f64)> = can.iter().map(|m| (*m, 1.0 / can.len() as f64)).collect();
                            match solver::audit_punish(&desk, &solver::audit_shelves(18), &q.s, x, r, &errs, q.real[x], budget) {
                                None => count("too big", 1),
                                Some((v, mixes, lost, slips, moves, secs)) => {
                                    // (--sure 1: is the new mix worth as much against EVERY turn the server takes)
                                    if num("--sure", 0.0) > 0.0 {
                                        let new: Vec<(RawTurn, f32)> = mixes[1].iter().map(|k| (k.0, k.1 as f32)).collect();
                                        let mine = solver::audit_value_in(&desk, &solver::audit_shelves(18), &q.s, 0, r, budget).map(|a| if x == 0 { a.1 } else { a.2 }).unwrap_or_default();
                                        if !mine.is_empty() {
                                            let (w, xs, ys) = if x == 0 { (v, &mine, &new) } else { (-v, &new, &mine) };
                                            let (bad, played) = every(e, &desk, p, &q.s, r, (w, xs, ys), num("--far", 1.0) as i32);
                                            count(&format!("{r} ticks: turns played against the new mix"), played);
                                            count(&format!("{r} ticks: the new mix {}", if bad.is_empty() { "holds the worth against every turn" } else { "HOLDS LESS" }), 1);
                                            if !bad.is_empty() {
                                                println!("DIFF punish r{r} {} {}: {}\n  {}", q.at, e.map.name, bad.join("; "), describe(e, &q.s));
                                            }
                                        }
                                    }
                                    count(&format!("{r} ticks: sides"), 1);
                                    let say = |m: &Vec<(RawTurn, f64)>| m.iter().map(|k| format!("{} {:.3}", show(e, &k.0), k.1)).collect::<Vec<_>>();
                                    println!("{}", serde_json::json!({ "at": q.at, "map": e.map.name, "bot": game.bots.get(x), "r": r, "worth": v, "real": show(e, &q.real[x]), "lost": lost, "slips": slips, "moves": moves, "secs": secs, "found": say(&mixes[0]), "new": say(&mixes[1]), "shots": q.s.n_projectiles, "dist": cheb(q.s.fighters[0].pos, q.s.fighters[1].pos) }));
                                }
                            }
                        }
                    }
                    "moves" => {
                        // what each move gives up as `grow3 --values` says it, against the one best mix of the other's
                        // that was found, and against the best mix that punishes the move most
                        for x in 0..2 {
                            let Some((v, all)) = solver::audit_moves(&desk, &solver::audit_shelves(18), &q.s, x, r, 12.0, num("--kept", 12.0), budget) else {
                                count("too big", 1);
                                continue;
                            };
                            count(&format!("{r} ticks: sides"), 1);
                            let worst = all.iter().filter(|a| a.1 <= 0.5).map(|a| a.4).fold(0.0, f64::max);
                            count(&format!("{r} ticks: sides, the worst of the moves up to 0.5 really {}", if worst <= 0.5 { "to 0.5" } else if worst <= 2.0 { "to 2" } else { "over 2" }), 1);
                            for (_, g, t, its, least) in &all {
                                count(&format!("{r} ticks: moves"), 1);
                                let of = |g: f64| if g <= 0.05 { "0" } else if g <= 0.5 { "to 0.5" } else if g <= 2.0 { "to 2" } else { "over 2" };
                                count(&format!("{r} ticks: number {:6}, really {}", of(*g), of(*least)), 1);
                                if *least < g - 0.02 {
                                    count(&format!("{r} ticks: THE NUMBER IS TOO MUCH"), 1);
                                    println!("DIFF moves r{r} {} {} fighter {}: {} gives up {g:.3}, really {least:.3}\n  {}", q.at, e.map.name, x + 1, show(e, t), describe(e, &q.s));
                                } else if *g <= 0.5 && *least > g + 1.0 {
                                    println!("more r{r} {} {} fighter {} (worth {v:.3}): {} gives up {g:.3}, against the best mix that punishes it most {its:.3}, with any shot {least:.3}\n  {}", q.at, e.map.name, x + 1, show(e, t), describe(e, &q.s));
                                }
                            }
                        }
                    }
                    "ready" => {
                        // more ready is never worse: the worth lies between those of the same position
                        // with one fighter's waits longer and the other's shorter, and the reverse
                        // (--more 1: frost of its own in the air, a longer power-up and, where nobody can die,
                        // more hp missing too, on positions by a pad)
                        let wide = num("--more", 0.0) > 0.0;
                        let mut base = q.s.clone();
                        if wide {
                            by_a_pad(e, &mut base, r as i32, &mut g);
                        }
                        let q = &Spot { s: base, at: q.at.clone(), real: q.real };
                        let gap = |s: &State, i: usize| num("--more", 0.0) > 1.0 || s.fighters[i].hp > solver::audit_harm(e, s, i, r);
                        let mut safe = gap(&q.s, 0) && gap(&q.s, 1);
                        let mut other = |more: usize| {
                            let mut st = q.s.clone();
                            if wide {
                                let less = 1 - more;
                                if g.below(2) == 0 {
                                    let f = &mut st.fighters[more];
                                    f.power_until = f.power_until.max(q.s.tick + g.below(r as usize + 2) as i32);
                                }
                                if g.below(2) == 0 {
                                    let f = &mut st.fighters[less];
                                    let u = q.s.tick + g.below(r as usize + 1) as i32;
                                    f.power_until = if u == q.s.tick || f.power_until == victris_engine::state::NO_BUFF { victris_engine::state::NO_BUFF } else { f.power_until.min(u) };
                                }
                                for i in (0..st.n_areas as usize).rev() {
                                    if st.areas[i].owner as usize == less && g.below(2) == 0 {
                                        st.areas.copy_within(i + 1.., i);
                                        st.n_areas -= 1;
                                    }
                                }
                                if g.below(2) == 0 {
                                    frost_near(e, &mut st, more, &mut g);
                                }
                                if safe && g.below(3) > 0 {
                                    let had = [st.fighters[0].hp, st.fighters[1].hp];
                                    st.fighters[more].hp -= g.below(30) as i32;
                                    let f = &mut st.fighters[less];
                                    f.hp += g.below((e.rules.max_hp - f.hp) as usize + 1) as i32;
                                    if !gap(&st, 0) || !gap(&st, 1) {
                                        (st.fighters[0].hp, st.fighters[1].hp) = (had[0], had[1]);
                                    }
                                }
                            }
                            for (i, f) in st.fighters.iter_mut().enumerate() {
                                for c in [&mut f.cd_move, &mut f.cd_dash].into_iter().chain(f.cd_attack.iter_mut()) {
                                    if g.below(2) == 0 {
                                        *c = if i == more { g.below((*c).max(0) as usize + 1) as i32 } else { (*c).max(0) + g.below(r as usize + 1) as i32 };
                                    }
                                }
                            }
                            st
                        };
                        let (up, down) = (other(0), other(1));
                        // (each of the three alone tells which rule it is)
                        safe &= up.fighters.iter().zip(&q.s.fighters).any(|(a, b)| a.hp != b.hp) || down.fighters.iter().zip(&q.s.fighters).any(|(a, b)| a.hp != b.hp);
                        if safe && wide {
                            count(&format!("{r} ticks: hp not the same, nobody can die"), 1);
                        }
                        let new = || solver::audit_shelves(16);
                        let solve = |s: &State| solver::audit_value_in(&desk, &new(), s, 0, r, budget);
                        let (Some(mid), Some(hi), Some(lo)) = (solve(&q.s), solve(&up), solve(&down)) else {
                            count("too big", 1);
                            continue;
                        };
                        count(&format!("{r} ticks: positions"), 1);
                        if (hi.0 - lo.0).abs() < 1e-4 {
                            count(&format!("{r} ticks: both ends worth the same"), 1);
                        }
                        if mid.0 > hi.0 + 1e-3 || mid.0 < lo.0 - 1e-3 {
                            count(&format!("{r} ticks: MORE READY IS WORSE"), 1);
                            println!("DIFF ready r{r} {} {}: {:.4} with fighter 1 less ready, {:.4} as it is, {:.4} with it more ready\n  {}\n  less {}\n  more {}", q.at, e.map.name, lo.0, mid.0, hi.0, describe(e, &q.s), describe(e, &down), describe(e, &up));
                        }
                        // a side's turns where it is less ready hold as much where it is more ready
                        if r <= num("--hold", 3.0) as u32 {
                            let (t, sum) = (std::time::Instant::now(), lo.1.iter().map(|m| m.1 as f64).sum::<f64>());
                            let mut worst = f64::INFINITY;
                            for o in p.turns(&q.s, 1, r) {
                                if t.elapsed().as_secs_f64() > budget {
                                    worst = f64::NAN;
                                    break;
                                }
                                worst = worst.min(lo.1.iter().map(|(m, k)| {
                                    let st = p.step(&q.s, *m, o);
                                    *k as f64 / sum * ((lead(&st) - lead(&q.s)) as f64 + if st.result.is_some() || r == 1 { 0.0 } else { solver::audit_value(&desk, &shelves, &st, 0, r - 1).0 })
                                }).sum());
                            }
                            if worst.is_nan() || lo.1.is_empty() {
                                count(&format!("{r} ticks: too many replies"), 1);
                            } else if worst < lo.0 - 0.02 {
                                count(&format!("{r} ticks: THE TURNS HOLD LESS"), 1);
                                println!("DIFF ready turns r{r} {} {}: {:.4} where it is less ready, its turns hold {worst:.4} here\n  {}\n  less {}", q.at, e.map.name, lo.0, describe(e, &q.s), describe(e, &down));
                            } else {
                                count(&format!("{r} ticks: its turns there hold as much here"), 1);
                            }
                        }
                    }
                    "held" => {
                        // what the store a bot plays from says of this position, a line for each depth and
                        // fighter; up to --proof ticks its turns are played against every reply
                        let st = held.as_ref().expect("--store FILE");
                        for d in 1..=r {
                            for seat in 0..2 {
                                let Some((v, mix)) = solver::audit_look(&desk, st, &q.s, seat, d) else { continue };
                                count(&format!("{d} ticks: in the store"), 1);
                                println!("{}", serde_json::json!({ "at": q.at, "map": e.map.name, "d": d, "x": seat, "worth": v, "turns": mix.len(), "shots": q.s.n_projectiles }));
                                if d > proof {
                                    continue;
                                }
                                let sum: f64 = mix.iter().map(|m| m.1 as f64).sum();
                                let (t, sign, mut worst) = (std::time::Instant::now(), if seat == 0 { 1.0 } else { -1.0 }, (f64::INFINITY, RawTurn::IDLE));
                                for o in p.turns(&q.s, 1 - seat, d) {
                                    if t.elapsed().as_secs_f64() > budget {
                                        worst.0 = f64::NAN;
                                        break;
                                    }
                                    let got: f64 = mix.iter().map(|(m, k)| {
                                        let st = if seat == 0 { p.step(&q.s, *m, o) } else { p.step(&q.s, o, *m) };
                                        *k as f64 / sum * (sign * (lead(&st) - lead(&q.s)) as f64 + if st.result.is_some() || d == 1 { 0.0 } else { solver::audit_value(&desk, &shelves, &st, seat, d - 1).0 })
                                    }).sum();
                                    if got < worst.0 {
                                        worst = (got, o);
                                    }
                                }
                                if worst.0.is_nan() || mix.is_empty() {
                                    count(&format!("{d} ticks: too many replies"), 1);
                                } else if worst.0 < v - 0.05 {
                                    count(&format!("{d} ticks: ITS TURNS GIVE LESS"), 1);
                                    println!("DIFF held turns r{d} {} {}: worth {v:.4} to fighter {}, its turns hold {:.4} against {}\n  {}", q.at, e.map.name, seat + 1, worst.0, show(e, &worst.1), describe(e, &q.s));
                                } else {
                                    count(&format!("{d} ticks: its turns hold the worth against every reply"), 1);
                                }
                            }
                        }
                    }
                    "price" => {
                        // what it costs to know what each move gives up at least, and how many more moves that rules out
                        for x in 0..2 {
                            let Some((v, secs, all)) = solver::audit_price(&desk, &solver::audit_shelves(18), &q.s, x, r, num("--kept", 0.5), budget) else {
                                count("too big", 1);
                                continue;
                            };
                            println!("{}", serde_json::json!({ "at": q.at, "map": e.map.name, "x": x, "r": r, "worth": v, "secs": secs, "moves": all, "shots": q.s.n_projectiles }));
                        }
                    }
                    "gives" => {
                        // --ats lines GAME:TICK X: what each of our moves really gives up (its best shot, against the mix that punishes it most)
                        static TEXT: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
                        let lines = TEXT.get_or_init(|| std::fs::read_to_string(opt("--ats").unwrap()).unwrap().lines().map(str::to_string).collect());
                        let f: Vec<&str> = lines[j].split_whitespace().collect();
                        let (x, d) = (f[1].parse::<usize>().unwrap(), r);
                        // --off t0,m2: their attack 0 and our attack 2 are not to be had
                        let mut s = q.s.clone();
                        for o in opt("--off").unwrap_or_default().split(',').filter(|o| !o.is_empty()) {
                            let who = if o.starts_with('t') { 1 - x } else { x };
                            s.fighters[who].cd_attack[o[1..].parse::<usize>().unwrap()] = 40;
                        }
                        let Some((v, all)) = solver::audit_moves(&desk, &solver::audit_shelves(18), &s, x, d, 1000.0, 1000.0, budget) else { count("too big", 1); continue };
                        count("graded", 1);
                        println!("GIVES {} {x} {v:.3}{}", f[0], all.iter().map(|a| format!(" {}:{:.3}:{}", a.0, a.4, a.2.pack().unwrap_or(0))).collect::<String>());
                    }
                    "sent" => {
                        // --ats lines GAME:TICK X TURN TURN ..: what each of these turns (packed) makes sure of against every reply
                        static TEXT: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
                        let lines = TEXT.get_or_init(|| std::fs::read_to_string(opt("--ats").unwrap()).unwrap().lines().map(str::to_string).collect());
                        let f: Vec<&str> = lines[j].split_whitespace().collect();
                        let (x, d, s) = (f[1].parse::<usize>().unwrap(), r, q.s.clone());
                        let Some((v, _)) = solver::audit_moves(&desk, &solver::audit_shelves(18), &s, x, d, 1000.0, 1000.0, budget) else { count("too big", 1); continue };
                        let sign = if x == 0 { 1.0 } else { -1.0 };
                        let mut said = format!("SENT {} {x} {v:.3}", f[0]);
                        for t in &f[2..] {
                            let m = RawTurn::unpack(t.parse().unwrap());
                            let mut worst = f64::INFINITY;
                            for o in p.turns(&s, 1 - x, d) {
                                let st = if x == 0 { p.step(&s, m, o) } else { p.step(&s, o, m) };
                                worst = worst.min(sign * (lead(&st) - lead(&s)) as f64 + if st.result.is_some() || d == 1 { 0.0 } else { solver::audit_value(&desk, &shelves, &st, x, d - 1).0 });
                            }
                            said += &format!(" {t}:{worst:.3}");
                        }
                        count("graded", 1);
                        println!("{said}");
                    }
                    "known" => {
                        // what `marshal::laidon::known` says for sure (the lines of --state have it: `known`, a list of
                        // x, r, `out` [move, hp at least], `mix` [turn, odds], `at_most`, `worth` [least, most]), against
                        // the solver's own answer to the very position and against every reply
                        let text = opt("--state").map(|f| std::fs::read_to_string(f).unwrap()).expect("--state FILE.jsonl");
                        let line: serde_json::Value = serde_json::from_str(text.lines().nth(j % text.lines().count()).unwrap()).unwrap();
                        for k in line["known"].as_array().unwrap() {
                            let (x, d) = (k["x"].as_u64().unwrap() as usize, k["r"].as_u64().unwrap() as u32);
                            let list = |n: &str| -> Vec<(u32, f64)> { k[n].as_array().map_or(Vec::new(), |l| l.iter().map(|m| (m[0].as_u64().unwrap() as u32, m[1].as_f64().unwrap())).collect()) };
                            let (outs, mut mix) = (list("out"), list("mix"));
                            // (or `turns`, [odds, turn] as a turn is sent: the form of the setups file)
                            for m in k["turns"].as_array().unwrap_or(&Vec::new()) {
                                mix.push((RawTurn::from_json(m.get(1), &e.rules).pack().unwrap(), m[0].as_f64().unwrap()));
                            }
                            let Some((v, all)) = solver::audit_moves(&desk, &solver::audit_shelves(18), &q.s, x, d, 1000.0, 1000.0, budget) else {
                                count("too big", 1);
                                continue;
                            };
                            let mut wrong = |what: &str, more: String| {
                                count(&format!("{d} ticks: {what} WRONG"), 1);
                                println!("DIFF known {what} r{d} {} {} fighter {} (worth {v:.3}): {more}\n  {}", line["g"], e.map.name, x + 1, describe(e, &q.s));
                            };
                            for (i, n) in ["least", "most"].iter().enumerate() {
                                if let Some(w) = k["worth"][i].as_f64() {
                                    count(&format!("{d} ticks: the {n} it is worth"), 1);
                                    if (w - v) * if i == 0 { 1.0 } else { -1.0 } > 0.02 {
                                        wrong(n, format!("said {w:.3}"));
                                    }
                                }
                            }
                            for (m, hp) in &outs {
                                count(&format!("{d} ticks: moves out"), 1);
                                match all.iter().find(|a| a.0 == *m as usize) {
                                    None => count(&format!("{d} ticks: moves out that can't be made"), 1),
                                    Some(a) if a.4 < hp - 0.02 => wrong("out", format!("{} said to give up {hp:.3}, really {:.3}", show(e, &a.2), a.4)),
                                    _ => (),
                                }
                            }
                            if mix.is_empty() {
                                continue;
                            }
                            let (sum, most) = (mix.iter().map(|m| m.1).sum::<f64>(), k["at_most"].as_f64().unwrap());
                            let (t, sign, mut worst) = (std::time::Instant::now(), if x == 0 { 1.0 } else { -1.0 }, (f64::INFINITY, RawTurn::IDLE));
                            for o in p.turns(&q.s, 1 - x, d) {
                                if t.elapsed().as_secs_f64() > budget {
                                    worst.0 = f64::NAN;
                                    break;
                                }
                                let got: f64 = mix.iter().map(|(m, w)| {
                                    let m = RawTurn::unpack(*m);
                                    let st = if x == 0 { p.step(&q.s, m, o) } else { p.step(&q.s, o, m) };
                                    w / sum * (sign * (lead(&st) - lead(&q.s)) as f64 + if st.result.is_some() || d == 1 { 0.0 } else { solver::audit_value(&desk, &shelves, &st, x, d - 1).0 })
                                }).sum();
                                if got < worst.0 {
                                    worst = (got, o);
                                }
                            }
                            if worst.0.is_nan() {
                                count(&format!("{d} ticks: too many replies"), 1);
                                continue;
                            }
                            count(&format!("{d} ticks: safe turns, said to give up {}", if most <= 0.5 { "to 0.5" } else { "over 0.5" }), 1);
                            if worst.0 < v - most - 0.05 {
                                wrong(if most <= 0.5 { "safe" } else { "safe over 0.5" }, format!("turns said to give up {most:.3}, they give up {:.3} against {}", v - worst.0, show(e, &worst.1)));
                            }
                        }
                    }
                    "leaves" => {
                        // where a move can end and its shot leave from, on every two tiles of the map within
                        // --near of each other: the solver's list against all 17 moves of the other played
                        let open = |p: [i32; 2]| p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && !e.map.is_wall(p);
                        let near = num("--near", 8.0) as i32;
                        let tiles: Vec<[i32; 2]> = (0..e.map.w * e.map.h).map(|t| [t % e.map.w, t / e.map.w]).filter(|p| open(*p)).collect();
                        let mut st = q.s.clone();
                        (st.n_projectiles, st.n_areas, st.result) = (0, 0, None);
                        for f in &mut st.fighters {
                            (f.cd_move, f.cd_dash) = (0, 0);
                            f.cd_attack.iter_mut().for_each(|c| *c = 0);
                        }
                        let moves: Vec<RawTurn> = std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)).collect();
                        for (i, a) in tiles.iter().enumerate().filter(|(i, _)| i % threads == j % threads) {
                            let far = *tiles.iter().max_by_key(|p| cheb(**p, *a)).unwrap();
                            for b in tiles.iter().filter(|b| *b != a && cheb(**b, *a) <= near) {
                                for (seat, mv) in moves.iter().enumerate().map(|(k, m)| ((i + k) % 2, *m)) {
                                    (st.fighters[seat].pos, st.fighters[1 - seat].pos) = (*a, *b);
                                    let [mine, all] = solver::audit_leaves(e, &st, seat, mv, far);
                                    count(&format!("{}: moves", e.map.name), 1);
                                    if mine != all {
                                        count(&format!("{}: ANOTHER LIST", e.map.name), 1);
                                        println!("DIFF leaves {} from {a:?} by {}, the other on {b:?}: solver {mine:?}, played {all:?}", e.map.name, show(e, &mv));
                                    }
                                }
                            }
                        }
                    }
                    "insides" => {
                        // every position a solve comes by with its worth, as `grow3 --situations` reads them:
                        // for two builds that differ on one position, to find the smallest they differ on
                        for (i, a) in solver::audit_inside(&desk, &solver::audit_shelves(18), &q.s, r, least, budget).unwrap().iter().enumerate() {
                            println!("{}", serde_json::json!({ "map": e.map.name, "g": format!("i{i}"), "t": a.s.tick, "x": a.seat, "d": a.r, "worth": a.worth, "dist": cheb(a.s.fighters[0].pos, a.s.fighters[1].pos), "shots": a.s.n_projectiles, "state": marshal::situation::to_json(e, &a.s) }));
                        }
                    }
                    "shelf" => {
                        // a store with some of the answers the solve itself comes by (never the
                        // position's own): the same worth, by turns that hold it?
                        let new = || solver::audit_shelves(18);
                        let all = solver::audit_inside(&desk, &new(), &q.s, r, least, budget).unwrap();
                        let (Some((v, ..)), top) = (solver::audit_value_in(&desk, &new(), &q.s, 0, r, budget), solver::audit_key(&desk, &q.s, 0, r)) else {
                            count("too big", 1);
                            continue;
                        };
                        let own = [top, solver::audit_key(&desk, &q.s, 1, r)];
                        for share in [0.03, 0.3, 0.7, 1.0] {
                            let had: Vec<&solver::Saved> = all.iter().filter(|a| !own.contains(&a.key) && (g.below(1000) as f64) < 1000.0 * share).collect();
                            let x = g.below(2);
                            let Some(((w, xs, ys), hits)) = solver::audit_shelved(&desk, &new(), &q.s, x, r, least, 3.0 * budget, &had) else {
                                count("too big with a store", 1);
                                continue;
                            };
                            let w = if x == 0 { w } else { -w };
                            count(&format!("{r} ticks: answers taken from the store"), hits);
                            if (v - w).abs() > 0.0011 {
                                count(&format!("{r} ticks: ANOTHER WORTH"), 1);
                                println!("DIFF shelf r{r} {} {}: {v:.4} by itself, {w:.4} with {} answers of a store, {hits} taken, for fighter {}\n  {}", q.at, e.map.name, had.len(), x + 1, describe(e, &q.s));
                                continue;
                            }
                            count(&format!("{r} ticks: same worth"), 1);
                            if r > 4 || share != 0.7 {
                                continue;
                            }
                            // (both mixes against every turn of the other's, by worths found without a store)
                            let (t, after) = (std::time::Instant::now(), new());
                            for (seat, mix) in [(x, &xs), (1 - x, &ys)] {
                                let sum: f64 = mix.iter().map(|m| m.1 as f64).sum();
                                if mix.is_empty() || (sum - 1.0).abs() > 0.02 {
                                    count(&format!("{r} ticks: NO TURNS"), 1);
                                    println!("DIFF shelf no turns r{r} {} {}: {} turns, together {sum}", q.at, e.map.name, mix.len());
                                    continue;
                                }
                                let (sign, mut worst) = (if seat == 0 { 1.0 } else { -1.0 }, (f64::INFINITY, RawTurn::IDLE));
                                for o in p.turns(&q.s, 1 - seat, r) {
                                    if t.elapsed().as_secs_f64() > budget {
                                        worst.0 = f64::NAN;
                                        break;
                                    }
                                    let got: f64 = mix.iter().map(|(m, k)| {
                                        let st = if seat == 0 { p.step(&q.s, *m, o) } else { p.step(&q.s, o, *m) };
                                        *k as f64 / sum * (sign * (lead(&st) - lead(&q.s)) as f64 + if st.result.is_some() { 0.0 } else { solver::audit_value(&desk, &after, &st, seat, r - 1).0 })
                                    }).sum();
                                    if got < worst.0 {
                                        worst = (got, o);
                                    }
                                }
                                if worst.0.is_nan() {
                                    count(&format!("{r} ticks: too many replies"), 1);
                                } else if worst.0 < sign * v - 0.02 {
                                    count(&format!("{r} ticks: ITS TURNS GIVE LESS"), 1);
                                    println!("DIFF shelf turns r{r} {} {}: worth {:.4} to fighter {}, its turns hold {:.4} against {}\n  {}", q.at, e.map.name, sign * v, seat + 1, worst.0, show(e, &worst.1), describe(e, &q.s));
                                } else {
                                    count(&format!("{r} ticks: its turns hold the worth against every reply"), 1);
                                }
                            }
                        }
                    }
                    "inside" => {
                        // what a solve saves on its way, some of it drawn at random, each solved again
                        // from nothing; and the turns saved against every turn of the other's
                        let all = solver::audit_inside(&desk, &solver::audit_shelves(18), &q.s, r, least, budget).unwrap();
                        count("answers saved", all.len() as u64);
                        // --store FILE: what that store says of all these positions
                        for a in &all {
                            let Some((v, mix)) = held.as_ref().and_then(|st| solver::audit_look(&desk, st, &a.s, a.seat, a.r)) else { continue };
                            count(&format!("{} ticks: in the store", a.r), 1);
                            if (v - a.worth).abs() > 0.0101 {
                                count(&format!("{} ticks: ANOTHER WORTH IN THE STORE", a.r), 1);
                                println!("DIFF held inside r{} of {} {}: {v:.4} in the store ({} turns), {:.4} solved now\n  {}", a.r, q.at, e.map.name, mix.len(), a.worth, describe(e, &a.s));
                            }
                        }
                        for d in least..=r {
                            let of: Vec<&solver::Saved> = all.iter().filter(|a| a.r == d).collect();
                            for _ in 0..draws.min(of.len()) {
                                let a = of[g.below(of.len())];
                                let new = solver::audit_shelves(16);
                                let Some((v, ..)) = solver::audit_value_in(&desk, &new, &a.s, a.seat, d, budget) else {
                                    count(&format!("{d} ticks: too big to solve again"), 1);
                                    continue;
                                };
                                // (kept to 0.01 hp)
                                if (v - a.worth).abs() > 0.0101 {
                                    count(&format!("{d} ticks: ANOTHER WORTH"), 1);
                                    println!("DIFF inside r{d} of {} {}: saved {:.4}, solved again {v:.4}\n  {}", q.at, e.map.name, a.worth, describe(e, &a.s));
                                    continue;
                                }
                                count(&format!("{d} ticks: same worth"), 1);
                                if d > 4 {
                                    continue;
                                }
                                if a.cut || a.mix.is_empty() {
                                    count(&format!("{d} ticks: no turns or some left out"), 1);
                                    continue;
                                }
                                let sum: f64 = a.mix.iter().map(|m| m.1 as f64).sum();
                                let sign = if a.seat == 0 { 1.0 } else { -1.0 };
                                let (t, mut late) = (std::time::Instant::now(), false);
                                let mut worst = (f64::INFINITY, RawTurn::IDLE);
                                for o in p.turns(&a.s, 1 - a.seat, d) {
                                    late |= t.elapsed().as_secs_f64() > budget;
                                    if late {
                                        break;
                                    }
                                    let got: f64 = a.mix.iter().map(|(m, w)| {
                                        let st = if a.seat == 0 { p.step(&a.s, *m, o) } else { p.step(&a.s, o, *m) };
                                        *w as f64 / sum * (sign * (lead(&st) - lead(&a.s)) as f64 + if st.result.is_some() { 0.0 } else { solver::audit_value(&desk, &new, &st, a.seat, d - 1).0 })
                                    }).sum();
                                    if got < worst.0 {
                                        worst = (got, o);
                                    }
                                }
                                if late {
                                    count(&format!("{d} ticks: too many replies"), 1);
                                } else if worst.0 < v - 0.05 {
                                    count(&format!("{d} ticks: ITS TURNS GIVE LESS"), 1);
                                    println!("DIFF inside turns r{d} of {} {}: worth {v:.4}, its turns hold {:.4} against {}\n  {}", q.at, e.map.name, worst.0, show(e, &worst.1), describe(e, &a.s));
                                } else {
                                    count(&format!("{d} ticks: its turns hold the worth against every reply"), 1);
                                }
                            }
                        }
                    }
                    "proof" => {
                        // the solver's own answer against every turn of this checker's lists, what is
                        // left being worth what the solver says one tick shallower: with that depth
                        // checked before, this proves the answer, on positions of any size
                        let t = std::time::Instant::now();
                        let Some((v, xs, ys)) = solver::audit_value_in(&desk, &shelves, &q.s, 0, r, budget) else {
                            count(&format!("{set}: too big"), 1);
                            continue;
                        };
                        let here = lead(&q.s);
                        let mut late = false;
                        let mut out = String::new();
                        let mut left: HashMap<Vec<i32>, f64> = HashMap::new();
                        // (what is left as far as a few ticks tell, and the least each fighter was shown to
                        // be held to: a turn that is far from good enough needs no more than that)
                        let mut guess: HashMap<Vec<i32>, f64> = HashMap::new();
                        let mut held: [HashMap<Vec<i32>, f64>; 2] = Default::default();
                        let mut by_limits = 0;
                        for who in 0..2 {
                            let against = if who == 0 { &ys } else { &xs };
                            let own: Vec<String> = (if who == 0 { &xs } else { &ys }).iter().map(|k| show(e, &k.0)).collect();
                            let sum: f64 = against.iter().map(|k| k.1 as f64).sum();
                            let sign = if who == 0 { 1.0 } else { -1.0 };
                            let all = p.turns(&q.s, who, r);
                            count("turns on this checker's lists", all.len() as u64);
                            // (those it plays first: they have to come to the worth itself)
                            let mut l: Vec<RawTurn> = (if who == 0 { &xs } else { &ys }).iter().map(|k| k.0).collect();
                            l.extend(all.into_iter().filter(|m| !own.contains(&show(e, m))));
                            let mut best: Option<(f64, RawTurn)> = None;
                            for m in l {
                                late |= t.elapsed().as_secs_f64() > 5.0 * budget;
                                if late {
                                    break;
                                }
                                let after: Vec<(f64, State, f64, Vec<i32>)> = against
                                    .iter()
                                    .map(|(o, pr)| {
                                        let st = if who == 0 { p.step(&q.s, m, *o) } else { p.step(&q.s, *o, m) };
                                        (*pr as f64 / sum, st, sign * (lead(&st) - here) as f64, if st.result.is_some() { Vec::new() } else { p.whole(&st, r - 1) })
                                    })
                                    .collect();
                                if limits && r > 4 && !own.contains(&show(e, &m)) {
                                    let near: Vec<f64> = after
                                        .iter()
                                        .map(|(_, st, _, k)| {
                                            if st.result.is_some() {
                                                0.0
                                            } else if let Some(v) = left.get(k) {
                                                sign * *v
                                            } else {
                                                sign * *guess.entry(k.clone()).or_insert_with(|| solver::audit_value(&desk, &shelves, st, 0, 3).0)
                                            }
                                        })
                                        .collect();
                                    let known: Vec<bool> = after.iter().map(|a| a.1.result.is_some() || left.contains_key(&a.3)).collect();
                                    let odds: f64 = after.iter().zip(&known).filter(|k| !k.1).map(|k| k.0.0).sum();
                                    let room = sign * v + 1e-3 - after.iter().zip(&near).map(|(a, n)| a.0 * (a.2 + n)).sum::<f64>();
                                    if room > 0.0 && odds > 0.0 {
                                        let fits = after.iter().zip(&near).zip(&known).all(|((a, n), known)| {
                                            let t = n + room / odds;
                                            *known || held[who].get(&a.3).is_some_and(|v| *v <= t) || solver::audit_no_more(&desk, &shelves, &a.1, who, r - 1, t, budget) && {
                                                held[who].insert(a.3.clone(), t);
                                                true
                                            }
                                        });
                                        if fits {
                                            by_limits += 1;
                                            continue;
                                        }
                                    }
                                }
                                let w: f64 = after
                                    .into_iter()
                                    .map(|(odds, st, gain, k)| odds * (gain + if st.result.is_some() { 0.0 } else { sign * *left.entry(k).or_insert_with(|| solver::audit_value(&desk, &shelves, &st, 0, r - 1).0) }))
                                    .sum();
                                let w = w - sign * v;
                                if best.is_none_or(|b| w > b.0) {
                                    best = Some((w, m));
                                }
                            }
                            if late {
                                break;
                            }
                            let (w, t) = best.unwrap();
                            if w > 2e-3 {
                                out += &format!("\n  fighter {}: {} is worth {w:.4} more than its best", who + 1, show(e, &t));
                            } else if w < -2e-3 {
                                out += &format!("\n  fighter {}: nothing comes nearer than {:.4} to what it says", who + 1, -w);
                            }
                        }
                        if late {
                            count(&format!("{set}: too big"), 1);
                            continue;
                        }
                        count("positions after one turn, solved", left.len() as u64);
                        count("turns ruled out without solving", by_limits);
                        for k in kinds(e, &q.s) {
                            count(&format!("  with {k}"), 1);
                        }
                        if out.is_empty() {
                            count(&format!("{set}: proved"), 1);
                            if show_each {
                                println!("proved r{r} {} {} worth {v:.4} {} ms: {}", q.at, e.map.name, t.elapsed().as_millis(), kinds(e, &q.s).join(", "));
                            }
                        } else {
                            count(&format!("{set}: A TURN DOES BETTER"), 1);
                            println!("DIFF proof r{r} {} {}: solver {v:.4}{out}\n  {}", q.at, e.map.name, describe(e, &q.s));
                        }
                    }
                    "die" => {
                        // can either be killed within the ticks, or both in one, if both play for it? By
                        // chance play that leans to it (so at least so often), against the solver's bound on
                        // the harm (so at most so often)
                        let [gun, ice, burst] = [p.arms.gun, p.arms.frost, p.arms.burst];
                        let mut dies = [false; 2];
                        let mut both = false;
                        let bound = [0, 1].map(|i| solver::audit_harm(e, &q.s, 1 - i, r) >= q.s.fighters[i].hp);
                        let can = solver::audit_can_die(&desk, &q.s, r);
                        for k in 0..num("--tries", 1500.0) as usize {
                            if both {
                                break;
                            }
                            // 0, 1: that one is to die; 2: both
                            let aim = k % 3;
                            let mut s = q.s;
                            for _ in 0..r {
                                let t = [0, 1].map(|i| {
                                    let l = p.moves(&s, i);
                                    let m = if g.below(2) == 0 { RawTurn::IDLE } else { l[g.below(l.len())] };
                                    if aim == i {
                                        return m;
                                    }
                                    let you = s.fighters[1 - i].pos;
                                    let off = if g.below(2) == 0 { [0, 0] } else { [g.below(3) as i32 - 1, g.below(3) as i32 - 1] };
                                    let at = [you[0] + off[0], you[1] + off[1]];
                                    let cd = &s.fighters[i].cd_attack;
                                    if cd[burst] == 0 && cheb(s.fighters[i].pos, you) <= 1 && g.below(2) == 0 {
                                        m.with_burst(burst as u8)
                                    } else if cd[gun] == 0 && g.below(8) > 0 {
                                        m.with_attack(gun as u8, at)
                                    } else if cd[ice] == 0 && g.below(8) > 0 {
                                        m.with_attack(ice as u8, at)
                                    } else {
                                        m
                                    }
                                });
                                e.step(&mut s, &t);
                                if s.result.is_some() {
                                    break;
                                }
                            }
                            let dead = [0, 1].map(|i| !s.fighters[i].alive);
                            both |= dead[0] && dead[1];
                            dies = [dies[0] || dead[0], dies[1] || dead[1]];
                        }
                        count("positions", 1);
                        count("someone was killed", (dies[0] || dies[1]) as u64);
                        count("both in one tick", both as u64);
                        count("the key says someone can die", can.unwrap_or(false) as u64);
                        if can == Some(false) && (dies[0] || dies[1]) || dies[0] && !bound[0] || dies[1] && !bound[1] {
                            println!("DIFF die r{r} {} {}: killed {dies:?}, though the solver says it cannot be (key {can:?}, harm {bound:?})\n  {}", q.at, e.map.name, describe(e, &q.s));
                        }
                        if quiet {
                            continue;
                        }
                        println!("DIE r{r} {} {} hp {} {} | seen {} {} both {} | at most {} {}", q.at, e.map.name, q.s.fighters[0].hp, q.s.fighters[1].hp, dies[0] as u8, dies[1] as u8, both as u8, bound[0] as u8, bound[1] as u8);
                    }
                    "say" => {
                        // only the solver's worth from both seats, to compare two builds on one draw
                        for x in 0..2 {
                            let t = std::time::Instant::now();
                            let v = solver::audit_value_in(&desk, &shelves, &q.s, x, r, budget).map(|v| format!("{:.4}", v.0));
                            println!("SAY r{r} job {j} {} {} seat {} | {} | {:.2}", q.at, e.map.name, x + 1, v.unwrap_or("late".into()), t.elapsed().as_secs_f64());
                        }
                    }
                    "next" => {
                        // what comes with an answer (`grow3 --next 1`), looked up as a bot would and held
                        // against `plain.rs`
                        let Some((v, on, mut said)) = solver::audit_next(&desk, &shelves, &q.s, r, budget) else {
                            count("too big", 1);
                            continue;
                        };
                        count("positions", 1);
                        // the next positions: no side is sure of more than they are worth, and the turns
                        // named see to what it is said to be sure of, whatever the other does (up to
                        // 961687a04 their odds are kept to three places: with a kill at stake that is worth up to 0.15 hp)
                        for _ in 0..12.min(said.len()) {
                            let (seat, st, sure, whole, mix) = said.swap_remove(g.below(said.len()));
                            let to = |v: f64| if seat == 0 { v } else { -v };
                            let w = to(p.worth(&st, r - 1));
                            let all: f64 = mix.iter().map(|m| m.1 as f64).sum();
                            let mut least = (f64::INFINITY, RawTurn::IDLE);
                            for t in p.turns(&st, 1 - seat, r - 1) {
                                let mut sum = 0.0;
                                for (m, odds) in &mix {
                                    let [a, b] = if seat == 0 { [*m, t] } else { [t, *m] };
                                    let end = p.step(&st, a, b);
                                    sum += *odds as f64 / all * to((lead(&end) - lead(&st)) as f64 + p.worth(&end, r - 2));
                                }
                                if sum < least.0 {
                                    least = (sum, t);
                                }
                            }
                            if p.over {
                                count("too big", 1);
                                break;
                            }
                            count("next positions", 1);
                            count(if whole { "  said to be all of its worth" } else { "  said to be sure of" }, 1);
                            count("  (sure of all it is worth)", (!whole && (sure - w).abs() <= 2e-3) as u64);
                            if sure > w + 2e-3 || whole && sure < w - 2e-3 || least.0 < sure - 0.01 {
                                count("NEXT WRONG", 1);
                                println!("DIFF next r{r} {} {} seat {} said {sure} whole {whole}, worth {w:.4}, its turns get {:.4} against {}: {}", q.at, e.map.name, seat + 1, least.0, show(e, &least.1), describe(e, &st));
                            }
                        }
                        // one shot more in the air, that crosses none of the tiles the plan of the one it
                        // could hit stands on: the worth is the same
                        let Some(on) = on else { count("without tiles to stand on", 1); continue };
                        let gun = p.arms.gun;
                        for _ in 0..10 {
                            let o = g.below(2);
                            let you = q.s.fighters[1 - o].pos;
                            let near = |g: &mut Rng, p: [i32; 2], n: i32| [0, 1].map(|k| p[k] + g.below(2 * n as usize + 1) as i32 - n);
                            let (from, aim) = (near(&mut g, you, 6), near(&mut g, you, 3));
                            if e.map.is_wall(from) || from == aim || q.s.n_projectiles >= 8 {
                                continue;
                            }
                            let mut shot = victris_engine::step::fired(&e.rules, gun, from, [aim[0] - from[0], aim[1] - from[1]]).unwrap();
                            let mut st = q.s;
                            (shot.id, shot.owner, shot.attack, shot.damage) = (st.next_projectile_id, o as u8, gun as u8, e.rules.attacks[gun].damage);
                            let (mut f, mut out, mut meets) = (shot, Vec::new(), [false; 2]);
                            for k in 0..r as usize {
                                let flies = victris_engine::step::fly_on(&e.map, &mut f, &mut out);
                                for (z, m) in meets.iter_mut().enumerate() {
                                    *m |= out.iter().any(|t| on[z][k].contains(&((t[1] * e.map.w + t[0]) as usize)));
                                }
                                if !flies {
                                    break;
                                }
                            }
                            st.projectiles[st.n_projectiles as usize] = shot;
                            st.n_projectiles += 1;
                            st.next_projectile_id += 1;
                            let w = p.worth(&st, r);
                            if p.over {
                                count("too big", 1);
                                break;
                            }
                            let moved = (w - v).abs() > 1e-3;
                            if meets[1 - o] {
                                count("shots more that cross those tiles", 1);
                                count("  and move the worth", moved as u64);
                                continue;
                            }
                            count("shots more that cross none", 1);
                            if moved {
                                count("STANDS ON WRONG", 1);
                                println!("DIFF stands r{r} {} {} worth {v:.4}, with a shot of {} from {from:?} to {aim:?} that crosses none of the tiles {w:.4}: {}", q.at, e.map.name, o + 1, describe(e, &q.s));
                            }
                        }
                    }
                    "turns" => {
                        // the solver's lists of turns at 1 to --r ticks, as a count and a sum over the turns
                        // that does not depend on their order, and one that does
                        use std::hash::{Hash, Hasher};
                        for seat in 0..2 {
                            for d in 1..=r {
                                let l = solver::audit_turns(e, &q.s, seat, d);
                                let (mut any, mut one) = (0u64, 0u64);
                                for t in &l {
                                    let mut h = std::collections::hash_map::DefaultHasher::new();
                                    show(e, t).hash(&mut h);
                                    any = any.wrapping_add(h.finish());
                                    one = one.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(h.finish());
                                }
                                println!("TURNS job {j} {} {} seat {} d{d} | {} {any:016x} | {one:016x}", q.at, e.map.name, seat + 1, l.len());
                            }
                        }
                    }
                    "kept" => {
                        // lists kept under a key that leaves some of the position out: the same as made
                        // anew? The position with other timers, and the other fighter elsewhere
                        let (mut n, mut last) = (0, 0);
                        for k in 0..60 {
                            let mut s = q.s;
                            if k > 0 {
                                let timers = [0, 0, 0, 1, 2, 3, 5, 6, 9, 14];
                                for f in &mut s.fighters {
                                    (f.cd_move, f.cd_dash) = ([0, 0, 1, 2, 3][g.below(5)], timers[g.below(10)]);
                                    for c in &mut f.cd_attack[..e.rules.attacks.len()] {
                                        *c = timers[g.below(10)];
                                    }
                                    (f.state, f.state_end) = if g.below(6) == 0 { (FState::Stunned, s.tick + g.below(3) as i32) } else { (FState::Idle, 0) };
                                }
                                let a = s.fighters[0].pos;
                                let far = [3, 9, 17, 27][g.below(4)];
                                let b = [a[0] + g.below(far) as i32 - far as i32 / 2, a[1] + g.below(far) as i32 - far as i32 / 2];
                                if b != a && b[0] >= 0 && b[1] >= 0 && b[0] < e.map.w && b[1] < e.map.h && !e.map.is_wall(b) {
                                    s.fighters[1].pos = b;
                                }
                            }
                            for seat in 0..2 {
                                for d in 1..=r {
                                    let [had, new] = solver::audit_kept(e, &s, seat, d);
                                    n += 1;
                                    let brief = |s: &State| format!("tick {} {:?}", s.tick, s.fighters.map(|f| (f.pos, f.state, f.state_end, f.cd_move, f.cd_dash, f.cd_attack)));
                                    // (every list made under one key against the first, and what was kept)
                                    let k = solver::audit_list_key(e, &s, seat, d);
                                    let (one, from, at) = first.entry(k).or_insert_with(|| (new.clone(), s, d));
                                    // (a shot that by the checker's own list can reach nothing is one more
                                    // way to do nothing)
                                    let shot = |t: &&RawTurn| matches!(t.attack, AttackIn::Named { target: TargetIn::Tile(_), .. });
                                    let bare = |l: &[RawTurn]| l.iter().filter(|t| !shot(t)).copied().collect::<Vec<_>>();
                                    let idle = |l: &[RawTurn], p: &mut Plain| bare(l) == bare(&new) && p.turns(&s, seat, d).iter().filter(shot).count() == 0;
                                    if had != new && idle(&had, p) || k != 0 && *one != new && idle(one, p) {
                                        count("different by shots that reach nothing", 1);
                                    } else if had != new || k != 0 && *one != new {
                                        count("DIFFERENT", 1);
                                        let l = if *one != new { &*one } else { &had };
                                        let only = |a: &[RawTurn], b: &[RawTurn]| a.iter().filter(|t| !b.contains(t)).take(6).map(|t| show(e, t)).collect::<Vec<_>>();
                                        println!("DIFF one key, two lists of {} and {}: {} seat {} d{d}: {}\n  only there {:?}\n  only here {:?}\n  there: d{at} {}", l.len(), new.len(), q.at, seat + 1, brief(&s), only(l, &new), only(&new, l), brief(from));
                                    }
                                }
                                let Some((had, _, far, pushes)) = solver::audit_last(e, &s, seat) else { continue };
                                // by its own reckoning: no repulsor that cannot come next to the other
                                let (me, you) = (&s.fighters[seat], &s.fighters[1 - seat]);
                                let burst = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Burst { .. }));
                                let go = |t: &RawTurn| if let DirIn::Dir(d) = t.dash { (e.rules.dash_distance, d) } else if let DirIn::Dir(d) = t.mv { (1, d) } else { (0, 0) };
                                let free = you.state == FState::Idle;
                                let theirs = if free && you.cd_dash <= 0 { e.rules.dash_distance } else { (free && you.cd_move <= 0) as i32 };
                                let [_, mut new] = solver::audit_kept(e, &s, seat, 1);
                                let most = new.iter().map(|t| go(t).0).max().unwrap_or(0);
                                new.retain(|t| !burst(t) || (0..=go(t).0).any(|k| { let v = victris_engine::geom::DIR_VEC[go(t).1 as usize]; cheb([me.pos[0] + k * v[0], me.pos[1] + k * v[1]], you.pos) <= theirs + 1 }));
                                last += 1;
                                if had != new || far < new.iter().map(|t| go(t).0).max().unwrap_or(0) || far > most || pushes != new.iter().any(burst) {
                                    count("DIFFERENT", 1);
                                    println!("DIFF last tick's list of {} kept, {} made, {far} {pushes}: {} seat {}: {s:?}", had.len(), new.len(), q.at, seat + 1);
                                }
                            }
                        }
                        count("lists the same or not", n);
                        count("lists of the last tick the same or not", last);
                    }
                    // the position whole, as `grow3 --situations` reads it
                    "dump" => {
                        let (g, t) = q.at.split_once(':').unwrap_or((&q.at, "0"));
                        println!("{}", serde_json::json!({ "map": e.map.name, "g": g, "t": q.s.tick, "at": t, "x": 0, "dist": cheb(q.s.fighters[0].pos, q.s.fighters[1].pos), "shots": q.s.n_projectiles, "state": marshal::situation::to_json(e, &q.s) }));
                    }
                    "what" => println!("job {j} {} {}: {}", q.at, e.map.name, describe(e, &q.s)),
                    "kids" => {
                        // pairs of turns the solver answers from one another though their fingerprints
                        // differ: is what they lead to worth the same?
                        let mut l = Vec::new();
                        let n = solver::audit_kids(&desk, &q.s, r, &mut |a, b| l.push((a, b)));
                        count("pairs", n[0]);
                        count("pairs of one code, two fingerprints", n[1]);
                        let mut wrong = 0;
                        for (a, b) in l {
                            let (x, y) = (p.step(&q.s, a[0], a[1]), p.step(&q.s, b[0], b[1]));
                            let mut after = |s: &State| {
                                if by_solver && s.result.is_none() { solver::audit_value(&desk, &shelves, s, 0, r - 1).0 } else { p.worth(s, r - 1) }
                            };
                            let (v, w) = (lead(&x) as f64 + after(&x), lead(&y) as f64 + after(&y));
                            if (v - w).abs() <= 1e-3 && x.result.is_some() == y.result.is_some() {
                                count("  worth the same", 1);
                                continue;
                            }
                            count("  WORTH OTHER", 1);
                            wrong += 1;
                            if wrong <= 2 {
                                println!("DIFF kids r{r} {} {}: {} / {} comes to {v:.4}, {} / {} to {w:.4}\n  {}\n  first {}\n  second {}", q.at, e.map.name, show(e, &a[0]), show(e, &a[1]), show(e, &b[0]), show(e, &b[1]), describe(e, &q.s), describe(e, &x), describe(e, &y));
                            }
                        }
                        count(&format!("{set}: {}", if wrong > 0 { "A PAIR ANSWERED WRONG" } else { "pairs right" }), 1);
                    }
                    "bounds" => {
                        // what a fighter can be sure of when the other knows its turns: the solver's
                        // quick bound and its long one against the engine
                        for i in 0..2 {
                            let sure = p.sure(&q.s, i, r, -1000, 1000, &mut HashMap::new());
                            if show_each {
                                println!("fighter {} is sure of {sure}", i + 1);
                            }
                            for a in sure - 3..=sure + 2 {
                                for quick in [true, false] {
                                    let says = solver::audit_bound(&desk, &q.s, i, r, a, quick);
                                    let name = if quick { "quick bound" } else { "long bound" };
                                    if says == (sure > a) {
                                        count(&format!("{name}: right"), 1);
                                    } else {
                                        count(&format!("{name}: WRONG, says {}", if says { "more than it is" } else { "less than it is" }), 1);
                                        println!("DIFF bounds r{r} {} {}: fighter {} is sure of {sure}, the {name} says {} than {a}\n  {}", q.at, e.map.name, i + 1, if says { "more" } else { "no more" }, describe(e, &q.s));
                                    }
                                }
                            }
                        }
                    }
                    "ice" => {
                        // the solver's own answer against every frost target after every move, what
                        // is left being worth what the solver says: is there one it does not know?
                        if !(0..2).any(|i| p.ready(&q.s, i, p.arms.frost)) {
                            continue;
                        }
                        let (v, xs, ys) = solver::audit_value(&desk, &shelves, &q.s, 0, r);
                        let here = lead(&q.s);
                        let mut out = String::new();
                        for who in (0..2).filter(|i| p.ready(&q.s, *i, p.arms.frost)).collect::<Vec<_>>() {
                            let against = if who == 0 { &ys } else { &xs };
                            let sum: f64 = against.iter().map(|k| k.1 as f64).sum();
                            let own = solver::audit_turns(e, &q.s, who, r).iter().filter(|t| matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == p.arms.frost)).count();
                            let mut best: Option<(f64, RawTurn)> = None;
                            let mut n = 0;
                            for m in p.moves(&q.s, who) {
                                for t in p.frosts(&q.s, who, m, r) {
                                    let t = m.with_attack(p.arms.frost as u8, t);
                                    let mut w = 0.0;
                                    for (o, pr) in against {
                                        let st = if who == 0 { p.step(&q.s, t, *o) } else { p.step(&q.s, *o, t) };
                                        w += *pr as f64 / sum * ((lead(&st) - here) as f64 + if st.result.is_some() { 0.0 } else { solver::audit_value(&desk, &shelves, &st, 0, r - 1).0 });
                                    }
                                    let w = if who == 0 { w - v } else { v - w };
                                    n += 1;
                                    if best.is_none_or(|b| w > b.0) {
                                        best = Some((w, t));
                                    }
                                }
                            }
                            count("frost turns there are", n);
                            count("frost turns on the solver's list", own as u64);
                            if let Some((w, t)) = best.filter(|b| b.0 > 2e-3) {
                                out += &format!("\n  fighter {}: {} is worth {w:.4} more than its best", who + 1, show(e, &t));
                                count("worth of the frost left out, in 1/1000 hp", (w * 1000.0) as u64);
                            }
                        }
                        if out.is_empty() {
                            count(&format!("{set}: no frost does better"), 1);
                        } else {
                            count(&format!("{set}: FROST DOES BETTER"), 1);
                            if !quiet {
                                println!("ICE r{r} {} {}: solver {v:.4}{out}\n  {}", q.at, e.map.name, describe(e, &q.s));
                            }
                        }
                    }
                    "wide" => {
                        // how many different shots there are when targets farther out are tried
                        for w in [8, 12, 16, 20, 25, 30, 45, 60, 90] {
                            let mut p = Plain::new(e, w);
                            let l: usize = (0..2).map(|i| p.turns(&q.s, i, r).len()).sum();
                            count(&format!("turns with targets up to {w:>2} tiles out"), l as u64);
                        }
                    }
                    "frost" => {
                        // both play at random for --r ticks; fighter 1 or 2 throws frost at a random tile in the first
                        for i in 0..2 {
                            let f = &q.s.fighters[i];
                            if f.state != FState::Idle || f.cd_attack[p.arms.frost] > 0 {
                                continue;
                            }
                            for _ in 0..200 {
                                let at = [f.pos[0] + g.below(15) as i32 - 7, f.pos[1] + g.below(15) as i32 - 7];
                                // past 3 ticks: only where the lists say it cannot matter
                                if r > 3 && cheb(at, q.s.fighters[1 - i].pos) <= p.ice_far(&q.s, i, r) + 1 {
                                    continue;
                                }
                                let m = p.moves(&q.s, i);
                                let m = m[g.below(m.len())];
                                let (mut a, mut b) = (q.s, q.s);
                                for k in 0..r {
                                    let o = p.turns(&a, 1 - i, (r - k).min(3));
                                    let o = o[g.below(o.len())];
                                    let (ta, tb) = if k == 0 { (m.with_attack(p.arms.frost as u8, at), m) } else {
                                        let l = p.turns(&a, i, (r - k).min(3));
                                        let t = l[g.below(l.len())];
                                        (t, t)
                                    };
                                    let put = |t: RawTurn| if i == 0 { [t, o] } else { [o, t] };
                                    e.step(&mut a, &put(ta));
                                    e.step(&mut b, &put(tb));
                                    count("ticks played with and without frost", 1);
                                    if [a.fighters[0].hp, a.fighters[1].hp] != [b.fighters[0].hp, b.fighters[1].hp] || a.fighters[0].pos != b.fighters[0].pos || a.fighters[1].pos != b.fighters[1].pos {
                                        count("FROST CHANGED SOMETHING", 1);
                                    }
                                    if a.result.is_some() || b.result.is_some() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    _ => panic!("worth, lists, keys, raw, proof, bounds, kids, frost, ice, wide or real"),
                }
                }
                }
            });
        }
    });
    let [turns, by] = solver::audit_peeked();
    if turns > 0 {
        println!("turns the solver looked at for an answer known to do: {turns}, answered so: {by}");
    }
    if folds {
        let [right, wrong] = solver::audit_fold(false);
        println!("pairs the solver answered from another, played: {right} the same, {wrong} OTHER");
    }
    println!("== {mode} r{r} seed {seed} {:.1} s", t0.elapsed().as_secs_f64());
    for (k, v) in tally.lock().unwrap().iter() {
        println!("   {k}: {v}");
    }
}
