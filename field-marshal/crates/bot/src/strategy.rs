//! The three layers in a move: the movement map and the searcher propose (`victris_engine::proposals`), the strategy
//! ranks them by the plan of the phase (`victris_engine::plan`), and the learned search picks among the top ones.
//!
//! Playbook: `plan_within` (hp): the search's root is held to the moves that do at most so much less for the plan than
//! the best one. `plan_price`: every hp a move is behind the best also costs it this much of the network's value.
//! `plan_ticks`: how far ahead ways into setups are looked for. `plan_terms`: every weight of the plans times this one
//! (`plan::NAMES`), to see what each does in games. `setups`: the folder of the setups.

use crate::policy::{setup_book, Playbook};
use crate::tracker::Tracker;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use victris_engine::movemap::GOS;
use victris_engine::plan::{rank, Plan, Ranked, Terms};
use victris_engine::proposals::Searcher;
use victris_engine::pvsearch::ATTACKS;
use victris_engine::state::{State, NO_BUFF};
use victris_engine::stayout::{go_of, Gos};
use victris_engine::{Engine, RawTurn};

/// What the plan asks of a search's root (`PvConfig::root_gos`, `root_price`, `root_with`).
#[derive(Clone, Copy, Debug)]
pub struct Root {
    pub gos: Gos,
    pub price: [f32; GOS],
    pub with: [[f32; GOS]; ATTACKS],
}

/// The ranked list of a position.
#[derive(Clone, Debug)]
pub struct Ranking {
    pub plan: Plan,
    pub weights: Terms,
    pub list: Vec<Ranked>,
}

thread_local! {
    /// by match and seat: who has had a power-up so far
    static HAD: RefCell<HashMap<(i64, usize), [bool; 2]>> = RefCell::new(HashMap::new());
    /// the last positions ranked, with what was asked of them: a move asks several times
    static LAST: RefCell<Vec<(State, usize, Ranking)>> = const { RefCell::new(Vec::new()) };
}

type Slot = &'static OnceLock<Option<Searcher>>;

fn slot(pb: &Playbook, e: &Engine) -> Slot {
    static ALL: OnceLock<Mutex<HashMap<(String, String, usize), Slot>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    all.entry((pb.setups.clone(), e.map.name.clone(), pb.plan_ticks)).or_insert_with(|| Box::leak(Box::default()))
}

/// The searcher for the map of `e`, worked out now if it is not there yet (some seconds).
pub fn work_out(pb: &Playbook, e: &Engine) -> Option<&'static Searcher> {
    slot(pb, e).get_or_init(|| Some(Searcher::new(e, setup_book(pb, e)?, pb.plan_ticks))).as_ref()
}

/// The searcher's moves in `s` for our fighter, ranked by the plan. None: the map has no setups or is still being worked
/// out, or one of the two is slowed or stunned.
pub fn ranking(t: &Tracker, pb: &Playbook, s: &State) -> Option<Ranking> {
    let (e, me) = (&t.engine, t.me);
    let searcher = slot(pb, e).get()?.as_ref()?;
    let had = HAD.with(|h| {
        let mut h = h.borrow_mut();
        if h.len() > 64 {
            h.retain(|k, _| k.0 == t.seed);
        }
        let had = h.entry((t.seed, me)).or_default();
        (0..2).for_each(|i| had[i] |= s.fighters[i].power_until != NO_BUFF);
        *had
    });
    if let Some(r) = LAST.with(|l| l.borrow().iter().find(|l| l.1 == me && l.0 == *s).map(|l| l.2.clone())) {
        return Some(r);
    }
    let plan = Plan::of(e, s, me, had);
    let mut weights = plan.weights();
    weights.iter_mut().zip(&pb.plan_terms).for_each(|(w, by)| *w *= *by as f32);
    let r = Ranking { plan, weights, list: rank(e, s, me, &weights, &searcher.propose(e, s, me)?) };
    LAST.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() >= 16 {
            l.remove(0);
        }
        l.push((*s, me, r.clone()));
    });
    Some(r)
}

/// What the plan asks of the root of a search from `s`; None when the layer is off or has nothing to say.
pub fn root(t: &Tracker, pb: &Playbook, s: &State) -> Option<Root> {
    if pb.plan_within <= 0.0 && pb.plan_price <= 0.0 {
        return None;
    }
    let r = ranking(t, pb, s)?;
    let (best, worst) = (r.list[0].all(), r.list.last()?.all());
    // (a move that is not on the list costs as much as the last one that is)
    let mut out = Root { gos: 0, price: [(best - worst) * pb.plan_price as f32; GOS], with: [[0.0; GOS]; ATTACKS] };
    for m in &r.list {
        let go = m.proposal.go;
        if pb.plan_within > 0.0 && best - m.all() <= pb.plan_within as f32 {
            out.gos |= 1 << go;
        }
        // (what an attack starts is taken off for that attack alone)
        out.price[go] = (best - m.worth) * pb.plan_price as f32;
        match m.proposal.starts {
            Some((Some(attack), _)) if attack < ATTACKS => out.with[attack][go] = -m.start * pb.plan_price as f32,
            Some((None, _)) => out.price[go] -= m.start * pb.plan_price as f32,
            _ => {}
        }
    }
    Some(out)
}

/// The turn of the setup that is on, where starting it is the best move for the plan: one of its turns by the shares
/// they were worked out with (`dice`: evenly from 0 to 1). The search has hardly any lines on such a turn, or none.
pub fn starts(t: &Tracker, pb: &Playbook, s: &State, dice: f64) -> Option<RawTurn> {
    if pb.plan_starts <= 0.0 || ranking(t, pb, s)?.list.first()?.start < pb.plan_starts as f32 {
        return None;
    }
    let book = setup_book(pb, &t.engine)?;
    let on = book.on(s, t.me)?;
    let turns = book.turns(&on);
    if traced().is_some() {
        let f = [t.me, 1 - t.me].map(|i| &s.fighters[i]);
        eprintln!("start {} {} {} net {} gain {} power {} | {:?}", t.seed, t.me, s.tick, on.entry.net, on.entry.gain, on.entry.power, f.map(|f| (f.pos, f.hp, f.cd_move, f.cd_dash, f.cd_attack, f.power_until - s.tick)));
        turns.iter().for_each(|t| eprintln!("   {:.2} {:?}", t.0, t.1));
    }
    let mut left = dice as f32 * turns.iter().map(|t| t.0).sum::<f32>();
    turns.iter().find(|t| {
        left -= t.0;
        left <= 0.0
    }).map(|t| t.1)
}

fn traced() -> Option<f32> {
    static OVER: OnceLock<Option<f32>> = OnceLock::new();
    *OVER.get_or_init(|| std::env::var("VICTRIS_PLAN_TRACE").ok()?.parse().ok())
}

/// With VICTRIS_PLAN_TRACE=HP in the environment: a line on stderr for every move the search chose in sight that is more
/// than HP behind the plan's best one, with both and what the search made of each.
pub fn trace(t: &Tracker, pb: &Playbook, s: &State, turn: &RawTurn, root: &[(RawTurn, u32, f32)]) {
    let Some(over) = traced() else { return };
    eprintln!("hp {} {} {} {} {}", t.seed, t.me, s.tick, s.fighters[t.me].hp, s.fighters[1 - t.me].hp);
    let Some(r) = (pb.plan_within > 0.0 || pb.plan_price > 0.0).then(|| ranking(t, pb, s)).flatten() else { return };
    let (best, Some(mine)) = (&r.list[0], r.list.iter().find(|m| m.proposal.go == go_of(turn))) else { return };
    let seen = |go: usize| root.iter().filter(|a| go_of(&a.0) == go).map(|a| (a.1, a.2)).fold((0, f32::MIN), |b, a| (b.0 + a.0, b.1.max(if a.0 > 0 { a.1 } else { f32::MIN })));
    if best.all() - mine.all() > over {
        let show = |m: &Ranked| format!("{} | {} | search {:?}", m.proposal, m.parts(&r.weights), seen(m.proposal.go));
        eprintln!("plan {} seat {} tick {} hp {} v {}: {}\n    best {:+.1} {}\n    mine {:+.1} {}", t.seed, t.me, s.tick, s.fighters[t.me].hp, s.fighters[1 - t.me].hp, r.plan.name(), best.all(), show(best), mine.all(), show(mine));
    }
}
