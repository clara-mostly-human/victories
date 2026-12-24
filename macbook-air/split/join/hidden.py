# the solver while the opponent is out of sight: python3 -I hidden.py FIELD-MARSHAL
import sys
R=sys.argv[1]+'/'
def edit(p, subs):
    s=open(R+p).read()
    for a,b in subs:
        assert s.count(a)==1,(p,s.count(a),a[:90])
        s=s.replace(a,b)
    open(R+p,'w').write(s)
edit('crates/bot/src/guide.rs',[
("""/// Seconds left.
fn left(how: &How) -> f64 {""","""/// The same for the positions the board may be in while the opponent is out of sight, likeliest first, each with its likelihood and
/// a search of its own that may begin later. One thread goes round them: all are solved for a tick more before any goes on.
/// A turn of ours is refused on all of them alike: when what it gives up on each, by the likelihoods, comes to `How::margin` more
/// than for the best turn. (It may be sure to lose on one position and right on the others.) Until each is solved for `LEAST`
/// ticks nothing is said.
pub fn start_round(e: &Engine, at: &[(State, f32)], me: usize, how: How) -> Vec<Beside> {
    let e = solver::lasting(e);
    let shared: Vec<Arc<Shared>> = at.iter().map(|_| Arc::new(Shared { guide: Arc::new(Guide::new(u32::MAX, 0, None)), view: None, waiting: Default::default(), said: Default::default() })).collect();
    let (sh, at) = (shared.clone(), at.to_vec());
    std::thread::spawn(move || round(e, &at, me, &how, &sh));
    shared.into_iter().map(|shared| Beside { guide: shared.guide.clone(), shared }).collect()
}

/// One of the positions of `start_round`.
struct Place {
    live: Live,
    /// its likelihood, all together 1
    odds: f64,
    depth: u32,
    worths: Vec<f64>,
    over: bool,
    /// the number of its search's lists last seen, and those lists, ours first
    seen: u32,
    lists: [Vec<RawTurn>; 2],
    /// what was asked last: how many of our turns (`Round::ours`) and of theirs, for how many ticks, and the answer
    asked: (usize, usize, u32),
    judged: Option<[Judged; 2]>,
    /// what each of our turns gives up at least and at most
    cost: Vec<[f64; 2]>,
}

/// The steps by which it is found out how much a refused turn gives up, in margins.
const STEPS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

fn round(e: &'static Engine, at: &[(State, f32)], me: usize, how: &How, sh: &[Arc<Shared>]) {
    let all: f64 = at.iter().map(|a| a.1 as f64).sum::<f64>().max(1e-9);
    let new = |a: &(State, f32)| Place { live: Live::new(e, &a.0, me, left(how), None, false), odds: a.1 as f64 / all, depth: 0, worths: Vec::new(), over: false, seen: 0, lists: Default::default(), asked: (0, 0, 0), judged: None, cost: Vec::new() };
    let mut places: Vec<Place> = at.iter().map(new).collect();
    // our turns in all the searches, in the order they came up
    let mut ours: Vec<RawTurn> = Vec::new();
    while left(how) > 0.001 {
        for (p, sh) in places.iter_mut().zip(sh) {
            if let Some((n, l)) = sh.guide.root(p.seen) {
                (p.seen, p.lists) = (n, ours_first(l, me));
                p.lists[0].iter().for_each(|t| if !ours.contains(t) { ours.push(*t) });
            }
        }
        // first what is solved but was not asked about every turn, the likeliest before the others
        let due = |p: &Place| !ours.is_empty() && p.depth >= LEAST && p.asked != (ours.len(), p.lists[1].len(), p.depth);
        if let Some(i) = places.iter().position(due) {
            let p = &mut places[i];
            let asked = (ours.len(), p.lists[1].len(), p.depth);
            if p.judge(&ours, how).is_none() {
                break;
            }
            p.asked = asked;
            if let Some(j) = &p.judged {
                // (turns only the solver knows are looked at on every position)
                j[0].more.iter().for_each(|t| if !ours.contains(t) { ours.push(*t) });
            }
            if !places.iter().any(|p| p.judged.is_none()) {
                say_round(&places, &ours, how, me, sh);
            }
            continue;
        }
        let Some(i) = (0..places.len()).filter(|i| !places[*i].over).min_by_key(|i| places[*i].depth) else {
            std::thread::sleep(Duration::from_micros(50));
            continue;
        };
        let p = &mut places[i];
        p.live.go_on(left(how));
        let Some(v) = p.live.worth(p.depth + 1) else { break };
        p.depth += 1;
        p.worths.push(v);
        p.over = p.depth >= how.ticks.max(how.further);
    }
}

impl Place {
    /// What each turn gives up here over the ticks solved. None: not finished in time.
    fn judge(&mut self, ours: &[RawTurn], how: &How) -> Option<()> {
        self.live.go_on(left(how));
        let (d, v) = (self.depth, self.worths[self.depth as usize - 1]);
        // (what was found over fewer ticks helps for turns asked about then; the lists only grow)
        let j = self.live.judge(d, v, [ours, &self.lists[1]], how.margin, how.ahead, self.judged.as_ref())?;
        let out: Vec<usize> = (0..ours.len()).filter(|i| !j[0].open[*i]).collect();
        let low = self.live.at_least(d, v, &out.iter().map(|i| ours[*i]).collect::<Vec<_>>(), &STEPS.map(|s| s * how.margin), how.ahead)?;
        let best = self.live.best(d)?;
        self.cost = ours.iter().map(|t| if best[0].iter().any(|m| m.0 == *t) { [0.0; 2] } else { [0.0, how.margin] }).collect();
        for (i, low) in out.into_iter().zip(low) {
            let next = STEPS.iter().map(|s| s * how.margin).find(|s| *s > low).unwrap_or(100.0);
            self.cost[i] = [low, next];
        }
        self.judged = Some(j);
        Some(())
    }
}

/// Tells each search which turns stand.
fn say_round(places: &[Place], ours: &[RawTurn], how: &How, me: usize, sh: &[Arc<Shared>]) {
    // (a turn that came up since the last question of a position is not known there)
    let sum = |i: usize, k: usize| places.iter().map(|p| p.odds * p.cost.get(i).map_or([0.0, 100.0][k], |c| c[k])).sum::<f64>();
    let best = (0..ours.len()).map(|i| sum(i, 1)).fold(f64::MAX, f64::min);
    let stands: Vec<bool> = (0..ours.len()).map(|i| sum(i, 0) < best + how.margin - 1e-6).collect();
    let ok = |t: &RawTurn| ours.iter().position(|q| q == t).is_none_or(|i| stands[i]);
    for (p, sh) in places.iter().zip(sh) {
        let Some(j) = p.judged.as_ref().filter(|_| p.seen > 0) else { continue };
        let us = Keep::Open(p.lists[0].iter().map(ok).collect(), j[0].more.iter().filter(|t| ok(t)).copied().collect());
        let them = Keep::Open((0..p.lists[1].len()).map(|i| j[1].open.get(i).copied().unwrap_or(true)).collect(), j[1].more.clone());
        let left = [p.lists[0].iter().filter(|t| ok(t)).count(), j[1].open.iter().filter(|o| **o).count() + j[1].more.len()];
        sh.guide.tell(Told { node: 0, ticks: p.depth, keep: if me == 0 { [us, them] } else { [them, us] }, further: Vec::new() });
        held(&sh.said).root.push(Stage { ticks: p.depth, worth: p.worths[p.depth as usize - 1], at: how.started.elapsed().as_secs_f64() * 1e3, of: [p.lists[0].len(), p.lists[1].len()], left });
    }
}

/// Seconds left.
fn left(how: &How) -> f64 {"""),
])
edit('crates/bot/src/policy.rs',[
("""    pub store_guide_busy: bool,
""","""    pub store_guide_busy: bool,
    /// The solver works on while the opponent is out of sight too (with `tree_pv_flow`): it goes round the tiles the opponent is thought
    /// to be on, and a turn is refused when what it gives up on each, by the tiles' weights, comes to `store_guide_hp` more than for
    /// the best turn (`guide::start_round`).
    pub store_guide_hidden: bool,
"""),
("""            store_guide_busy: false,
""","""            store_guide_busy: false,
            store_guide_hidden: false,
"""),
("""    // for each search on the GPU: ms since the turn came at its start, its end, and when it ended
""","""    // `store_guide_hidden`: the exact solver goes round the same positions meanwhile
    let known = s.fighters[1 - me];
    let beside: Vec<crate::guide::Beside> = if pb.store_guide_hidden && pb.store_guide > 0 && flow.is_some() {
        let at: Vec<(State, f32)> = places
            .iter()
            .map(|(o, w)| {
                let mut root = *s;
                root.fighters[1 - me] = victris_engine::state::Fighter { hp: known.hp, ..*o };
                (root, *w)
            })
            .collect();
        crate::guide::start_round(e, &at, me, guide_how(pb, None, started, started + std::time::Duration::from_millis(deadline)))
    } else {
        Vec::new()
    };
    // for each guess its weight, our turns there, and those the solver left standing
    let mut stood: Vec<(f32, Vec<(RawTurn, u32, f32)>, Option<Vec<bool>>)> = Vec::new();
    // for each search on the GPU: ms since the turn came at its start, its end, and when it ended
"""),
("""            times.push([from, from + left, 0]);
""","""            times.push([from, from + left, 0]);
            f.guide = beside.get(guesses.len()).map(|b| b.guide.clone());
"""),
("""        let (r, gained, value, lines) = if let Some(f) = found {
""","""        let settled = found.as_mut().and_then(|f| f.settled[me].take());
        let (r, gained, value, lines) = if let Some(f) = found {
"""),
("""        done += lines;
        let visits: f32 = r[me].iter()""","""        done += lines;
        if !beside.is_empty() {
            stood.push((weight, r[me].clone(), settled));
        }
        let visits: f32 = r[me].iter()"""),
("""    let took = started.elapsed().as_millis() as u64;
    if !times.is_empty() && pb.tree_iters == 0 && took > deadline + 15 {
""","""    if !beside.is_empty() {
        for (b, (_, list, settled)) in beside.iter().zip(&mut stood) {
            heard_since(&b.guide, me, list, settled);
        }
        let most = |l: &[(RawTurn, f32, f32)]| l.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0);
        let was = most(&pooled);
        if let Some(l) = standing_somewhere(&stood) {
            pooled = l;
        }
        // (the solver got as far as this on all of them)
        let words: Vec<_> = beside.iter().take(stood.len()).map(|b| b.said().root.last().map(|g| (g.ticks, g.at, g.worth, [g.of[0], g.of[1], g.left[0], g.left[1]]))).collect();
        let last = words.iter().copied().min_by_key(|w| w.map_or(0, |w| w.0)).flatten();
        SOLVER_SAID.with(|l| l.set(Some(SolverSaid { last, changed: most(&pooled) != was })));
        note = if note == "pv-gpu-flow-guess" { "pv-gpu-flow-guess-guided" } else { note };
    }
    let took = started.elapsed().as_millis() as u64;
    if !times.is_empty() && pb.tree_iters == 0 && took > deadline + 15 {
"""),
("""/// How the playbook wants the solver beside a search (`store_guide`).
""","""/// What a solver said after the search beside it had ended, for fighter `me`: `settled` for the turns of `list` by its last word.
fn heard_since(g: &victris_engine::pvsearch::Guide, me: usize, list: &[(RawTurn, u32, f32)], settled: &mut Option<Vec<bool>>) {
    for w in g.heard() {
        if let victris_engine::pvsearch::Keep::Open(open, more) = &w.keep[me] {
            let l: Vec<bool> = list.iter().enumerate().map(|(i, a)| open.get(i).copied().unwrap_or(false) || more.contains(&a.0)).collect();
            if open.len() <= list.len() && l.contains(&true) {
                *settled = Some(l);
            }
        }
    }
}

/// Our turns over all guesses at a hidden opponent, with the lines each took by the guesses' weights and their mean result, without
/// those the solver refused (it says the same of a turn on every guess it was asked on). None where it left nothing that lines went to.
fn standing_somewhere(guesses: &[(f32, Vec<(RawTurn, u32, f32)>, Option<Vec<bool>>)]) -> Option<Vec<(RawTurn, f32, f32)>> {
    let said = |t: &RawTurn, what: bool| guesses.iter().any(|g| g.2.as_ref().is_some_and(|l| g.1.iter().position(|a| a.0 == *t).is_some_and(|i| l[i] == what)));
    let mut out: Vec<(RawTurn, f32, f32)> = Vec::new();
    for (weight, list, _) in guesses {
        let list: Vec<_> = list.iter().filter(|a| a.1 > 0 && (said(&a.0, true) || !said(&a.0, false))).collect();
        let lines = list.iter().map(|a| a.1 as f32).sum::<f32>().max(1.0);
        for a in list {
            let part = weight * a.1 as f32 / lines;
            match out.iter_mut().find(|b| b.0 == a.0) {
                Some(b) => {
                    b.2 = (b.2 * b.1 + a.2 * part) / (b.1 + part).max(1e-9);
                    b.1 += part;
                }
                None => out.push((a.0, part, a.2)),
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// How the playbook wants the solver beside a search (`store_guide`).
"""),
])

edit('crates/bot/src/policy.rs',[('("store_guide_busy", &mut p.store_guide_busy)]','("store_guide_busy", &mut p.store_guide_busy), ("store_guide_hidden", &mut p.store_guide_hidden)]')])
edit('crates/bot/src/storeplay.rs',[("""        pub fn stopped(&self) -> bool {
            self.c.stop
        }
""","""        /// For turns of ours that `judge` ruled out over `d` ticks: the highest of `steps` (rising, from its margin on) that each gives
        /// up more than against the other's best mix, 0 when not even the first. None: not finished in time.
        pub fn at_least(&mut self, d: u32, v: f64, list: &[RawTurn], steps: &[f64], ahead: bool) -> Option<Vec<f64>> {
            if list.is_empty() {
                return Some(Vec::new());
            }
            let late_hp = if ahead { landing(&self.s, d) } else { 0 };
            let (c, s) = (&mut self.c, self.s);
            c.depth = d;
            let theirs = c.memo.get(&key(&s, d))?.ys.clone();
            let all: f64 = theirs.iter().map(|m| m.1 as f64).sum();
            let mut side = [listed(c.e, &s, c.x, d), listed(c.e, &s, 1 - c.x, d)];
            let mut at: [Vec<usize>; 2] = Default::default();
            for (z, asked) in [list.to_vec(), theirs.iter().map(|m| m.0).collect()].into_iter().enumerate() {
                let (own, mut new) = (side[z].turns.len(), Vec::<RawTurn>::new());
                for t in &asked {
                    let i = side[z].find(t).or_else(|| new.iter().position(|q| q == t).map(|i| own + i)).unwrap_or_else(|| {
                        new.push(*t);
                        own + new.len() - 1
                    });
                    at[z].push(i);
                }
                if !new.is_empty() {
                    side[z] = std::rc::Rc::new(Listed::new(c.e, side[z].turns.iter().copied().chain(new).collect()));
                }
            }
            let turns = [&side[0].turns[..], &side[1].turns[..]];
            let mut kids = Kids::new(c, &s, side.clone(), d);
            let mut out = Vec::with_capacity(list.len());
            for q in &at[0] {
                let on: Vec<(f64, usize, usize)> = theirs.iter().zip(&at[1]).map(|(m, a)| (m.1 as f64 / all, *q, *a)).collect();
                let more = late_hp as f64 + if ahead { thrown(c.e, &turns[0][*q]) as f64 } else { 0.0 };
                let mut low = 0.0;
                for step in steps {
                    let mut rests = [Why::of(d), Why::of(d)];
                    let how = if on.len() == 1 { Try::Limits } else { Try::Worths };
                    let holds = beats_kids(c, &s, turns, &mut kids, c.x, &on, v - step - more - SAME, how, &mut rests).is_some();
                    if c.stop || c.t0.elapsed().as_secs_f64() > c.budget {
                        return None;
                    }
                    if holds {
                        break;
                    }
                    low = *step;
                }
                out.push(low);
            }
            Some(out)
        }

        pub fn stopped(&self) -> bool {
            self.c.stop
        }
""")])
