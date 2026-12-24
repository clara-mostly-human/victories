//! The three layers as one player: the movement map crossed with the setups and the shots (`victris_engine::tactics`), the exact
//! solver for the next 3 ticks, and the strategy's nudge. For each turn it says what is played and what each layer said of every way to play it.

use crate::endworth::{Counted, Places};
use crate::{Answer, Ask, Exact};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::time::Instant;
use victris_engine::cooling::Cooling;
use victris_engine::heals::Heals;
use victris_engine::healths::Healths;
use victris_engine::late::Late;
use victris_engine::courses::{Courses, Mind};
use victris_engine::crossing::{onepass::{afar::Afar, hot::Hot, oneturn::near_waits, icy::Icy, padtables::{self, PadTables}, ring::Ring, settled::{Running, Settled}, struck::Struck, OnePass, Paid}, Crossing};
use victris_engine::geom::{chebyshev, P};
use victris_engine::mapped;
use victris_engine::movemap::{facts::Facts, turn_of, Wait, GOS};
use victris_engine::guess::{Guess, RARE};
use victris_engine::patterns::{look, Patterns, LIKELY, WIDE};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{Judge, PvConfig, Search};
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::{Area, State};
use victris_engine::tactics::{attack_of, played, settle, turn, Shares, Turn};
use victris_engine::{Engine, RawTurn};

/// The ticks the exact solver looks ahead, unless told otherwise (`solver`).
const EXACT: u32 = 3;
/// How far from the edge of our frost the other counts as near it, in tiles.
const OURS_NEAR: i32 = 1;
/// `Layers::further`: how much worse than the position a way counts that no line went through (of 1, a sure win), and how many lines outweigh that.
const UNTRIED: f32 = 0.2;
const DOUBT: f32 = 3.0;
/// The ways the search had none of.
const ELSE: (usize, Option<usize>) = (usize::MAX, None);
/// What the judge's points are of a sure win.
const SURE: f32 = 50.0;

/// What can be changed about the live turn, for tests (`Layers::set`; in the environment VICTRIS_LAYERS_ and the word in capitals).
const SWITCHES: [&str; 41] = ["met", "lines", "guess", "heals", "like", "flown", "fires", "tiles", "shoved", "blind", "own", "slams", "moved", "healths", "closing", "follow", "ring", "played", "thrown", "taken", "walk", "cooling", "ahead", "mark", "press", "ends", "solver", "unlisted", "blast", "saves", "pads", "icy", "share", "caught", "here", "guard", "plan", "answer", "struck", "deep", "uses"];

pub struct Layers {
    pub e: &'static Engine,
    pub o: OnePass<'static>,
    exact: Exact,
    /// the weights of the other's move this very turn (`habits::Part::All`)
    pub now: Vec<f32>,
    /// how much each part of a way counts; `dash` 0 and 0: not looked at
    shares: Shares,
    /// an attack the solver leaves out because it can't matter within its ticks (a frost goes off after them) gives up what the move alone does
    unlisted: bool,
    /// the exact solver counts what the settled tables say of the places at its last tick
    ends: bool,
    /// the ticks the exact solver looks ahead at most, with a frost near as many as it takes to go off: `EXACT` first, then as many more as it has time for
    solver: u32,
    /// what positions brought in real games, looked at where it has a share (`Shares::like`)
    patterns: Option<Patterns>,
    /// what the other does this very turn, its weapon too, and how many of its turns the positions are looked at with (0: the habits' moves, no weapon)
    guess: Option<Guess>,
    /// a smaller one for the many positions of the search over plans (weapon and move alone)
    quick: Option<Guess>,
    turns: usize,
    /// how much it counts, out of the other's sight, what coming into it brings by the patterns (`Patterns::met`)
    met: f32,
    /// what judges the positions of the search turn after turn (`further`), and how many lines it has; 0: no search
    judge: Option<Patterns>,
    lines: u32,
    /// MAP.net.json: today's network, that then searches turn after turn in place of the judge (on trial: do the layers bring it anything?)
    net: Option<PvNet>,
    /// the ticks its lines go on for, over plans in place of single turns (`Courses`); 0: turn after turn
    onward: i32,
}

/// What the exact solver says of a turn: as it is, with us not able to dash after it, and with them not able to.
pub struct Judged {
    pub as_is: Answer,
    pub without: [Option<Answer>; 2],
    /// how many ticks it looked ahead
    pub ticks: u32,
}

/// What every position is worth (`settled`): as they are made, and as `Settled::pack` puts them down.
pub enum Tables {
    Plain(Vec<u8>),
    Packed(&'static [u8]),
}

/// The judge of the search turn after turn: what positions brought in played games, and what is played in them.
pub struct ByPatterns<'a> {
    l: &'a Layers,
    judge: &'a Patterns,
    guess: &'a Guess,
    near: Vec<u8>,
}

impl Judge for ByPatterns<'_> {
    fn value(&self, s: &State) -> (f32, Box<[f32]>) {
        let rows = [0, 1].map(|x| look(&self.l.o, self.l.e, s, x, &self.near));
        let [a, b] = [0, 1].map(|x: usize| self.judge.worth(&rows[x]));
        (((a - b) / 2.0 / SURE).tanh(), rows.concat().into())
    }

    fn turns(&self, s: &State, rows: &[f32], root: bool) -> [Vec<(RawTurn, f32)>; 2] {
        if root {
            return [0, 1].map(|x| self.guess.turns(&self.l.o, self.l.e, s, x, &self.near, 1.0, usize::MAX));
        }
        let (a, b) = rows.split_at(WIDE);
        self.guess.both(&self.l.o, self.l.e, s, [a, b].map(|r| Some(r.try_into().unwrap())), RARE)
    }
}

impl Mind for ByPatterns<'_> {
    fn worth(&self, s: &State) -> f32 {
        self.value(s).0
    }

    fn turns(&self, s: &State, who: [bool; 2], root: bool) -> [Vec<(RawTurn, f32)>; 2] {
        if root {
            return Judge::turns(self, s, &[], true);
        }
        let rows = [0, 1].map(|x| who[x].then(|| look(&self.l.o, self.l.e, s, x, &self.near)));
        self.l.quick.as_ref().unwrap_or(self.guess).both(&self.l.o, self.l.e, s, rows.each_ref().map(Option::as_ref), RARE)
    }
}

/// A turn worked out.
pub struct Played {
    pub turn: RawTurn,
    pub found: Turn,
    /// milliseconds: the ticks ahead, and the exact solver (they run side by side)
    pub ms: [f64; 2],
    /// the ticks the exact solver looked ahead; 0: it had no answer
    pub ticks: u32,
}

impl Layers {
    /// The layers from a folder with a map's files, `map` the beginning of their names: MAP-5hp.pack, MAP.habits.json, MAP.hot, MAP.onepass, and MAP.pads,
    /// MAP.cooling (`Cooling`) and MAP.frost.json where they are there (`new` says what each is). The first time MAP.settled is put beside them: the same as MAP.onepass, ready to be looked up in.
    pub fn open(e: &Engine, folder: &str, map: &str, deep: usize) -> Result<Layers, String> {
        let path = |end: &str| std::path::PathBuf::from(format!("{folder}/{map}{end}"));
        let read = |end: &str| std::fs::read(path(end)).map_err(|e| format!("{}: {e}", path(end).display()));
        let habits = String::from_utf8(read(".habits.json")?).map_err(|e| e.to_string())?;
        let changed = |end: &str| std::fs::metadata(path(end)).and_then(|m| m.modified()).ok();
        let settled = changed(".settled").filter(|t| changed(".onepass").is_none_or(|made| made <= *t)).and_then(|_| mapped::file(&path(".settled")).ok());
        let tables = match settled {
            Some(b) => Tables::Packed(b),
            None => Tables::Plain(read(".onepass")?),
        };
        let packed = matches!(tables, Tables::Packed(_));
        let mut l = Layers::new(e, &read("-5hp.pack")?, &habits, &read(".hot")?, tables, mapped::file(&path(".pads")).ok().map(Into::into), read(".frost.json").ok().as_deref(), deep)?;
        if let (Ok(b), Some(about)) = (mapped::file(&path(".late")), read(".late.json").ok()) {
            l.o.closing = Some(Late::read(l.o.c, b.into(), &serde_json::from_slice(&about).map_err(|e| e.to_string())?)?);
        }
        if let Ok(b) = mapped::file(&path(".health")) {
            l.o.healths = Some(Healths::read(e, l.o.c, b.into())?);
        }
        if let Ok(b) = read(".heals") {
            l.o.heals = Some(Heals::read(e, l.o.c, b)?);
        }
        if let Ok(b) = mapped::file(&path(".cooling")) {
            l.o.cooling = Some(Cooling::read(b.into(), l.o.c.places())?);
        }
        if let Ok(b) = read(".patterns") {
            l.patterns = Some(Patterns::read(&b)?);
        }
        if let Ok(b) = read(".judge") {
            l.judge = Some(Patterns::read(&b)?);
        }
        l.net = path(".net.json").exists().then(|| PvNet::load(&path(".net.json")).ok_or("cannot read the network")).transpose()?;
        if let Ok(b) = read(".quick") {
            l.quick = Some(Guess::read(&b)?);
        }
        if let Ok(b) = read(".guess") {
            l.guess = Some(Guess::read(&b)?);
        }
        if !packed && l.o.settled.running() {
            // (a folder that can't be written to is no reason not to play)
            let new = path(&format!(".settled.{}", std::process::id()));
            let put = std::fs::File::create(&new).and_then(|f| l.o.settled.pack(&mut std::io::BufWriter::new(f))).and_then(|_| std::fs::rename(&new, path(".settled")));
            if put.is_err() {
                let _ = std::fs::remove_file(&new);
            }
        }
        Ok(l)
    }

    /// `pack`: the setups of the map (`setuppack`), `habits`: the weights of `bin/habits`, with what we and they get at an average place
    /// ("mean"), what a setup played brings and costs ("paid") and where the tables are those for all states of the power-ups what they were made with ("running"), `hot`: what
    /// gun, push and frost bring (`bin/hot`), `tables`: what every position is worth once every weapon is ready (`settled`; by `bin/onepass`, or the GPU program), `pads`: what the power pads add to that (`padtables`), `icy`: the formula for a frost on someone who can't leave (`icy`), `deep`: the ticks gone through with the real waits at most.
    #[allow(clippy::too_many_arguments)]
    pub fn new(e: &Engine, pack: &[u8], habits: &str, hot: &[u8], tables: Tables, pads: Option<Cow<'static, [u8]>>, icy: Option<&[u8]>, deep: usize) -> Result<Layers, String> {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let habits: Value = serde_json::from_str(habits).map_err(|e| e.to_string())?;
        let weights = |k: &str| -> Result<Vec<f32>, String> { serde_json::from_value(habits["weights"][k].clone()).map_err(|e| format!("{k}: {e}")) };
        let pack: &'static Pack = Box::leak(Box::new(Pack::from_bytes(e, pack)?));
        let facts: &'static Facts = Box::leak(Box::new(Facts::of(e)));
        let mut c = Crossing::new(e, facts, pack, weights("weapons, now")?);
        c.real = 12.max(deep);
        let c: &'static Crossing<'static> = Box::leak(Box::new(c));
        let mut o = OnePass::new(e, c, Hot::read(e, c.m, hot)?);
        o.paid = habits.get("paid").map(Paid::read).transpose()?.unwrap_or_default();
        let mean = serde_json::from_value(habits["mean"].clone()).map_err(|e| format!("mean: {e}"))?;
        let running = habits.get("running").map(Running::read).transpose()?;
        let places = c.places();
        o.settled = match tables {
            Tables::Plain(b) => Settled::read(&b, places, mean, running)?,
            Tables::Packed(b) => Settled::packed(b, places, mean, running.ok_or("the packed tables are those for all power-ups")?)?,
        };
        let per_hp = habits.get("pads per hp").map(|v| serde_json::from_value(v.clone())).transpose().map_err(|e| format!("pads per hp: {e}"))?.unwrap_or(padtables::PER_HP);
        o.pads = pads.map(|b| PadTables::read(e, c.m, b, per_hp)).transpose()?;
        o.icy = icy.map(|b| Icy::read(c.m, b)).transpose()?;
        o.deep = deep;
        o.struck = Some(Struck::of(e, &o));
        o.ring = Some(Ring::of(e, c));
        let mut l = Layers { e, o, exact: Exact::new(e), now: weights("all, now")?, shares: Shares::default(), unlisted: true, solver: EXACT + 1, ends: false, patterns: None, guess: None, quick: None, net: None, turns: 0, met: 0.0, judge: None, lines: 0, onward: 0 };
        for (k, x) in habits["live"].as_object().into_iter().flatten() {
            l.set(k, x.as_str().ok_or("live: numbers with commas between them")?);
        }
        for k in SWITCHES {
            if let Ok(x) = std::env::var(format!("VICTRIS_LAYERS_{}", k.to_uppercase())) {
                l.set(k, &x);
            }
        }
        Ok(l)
    }

    /// One of `SWITCHES`; numbers with commas between them.
    pub fn set(&mut self, k: &str, x: &str) {
        let v: Vec<f32> = x.split(',').map(|x| x.parse().unwrap()).collect();
        let o = &mut self.o;
        match k {
            "caught" => o.caught = [v[0], v[1]],
            "thrown" => o.thrown = v[0] != 0.0,
            "slams" => o.slams = v[0] != 0.0,
            "own" => o.own = v[0] as u8,
            "moved" => o.moved = v[0] != 0.0,
            "flown" => o.flown = Some(v[0]).filter(|x| *x >= 0.0),
            "tiles" => o.tiles = v[0] as u8,
            "fires" => o.fires = Some(v[0]).filter(|x| *x >= 0.0),
            "shoved" => o.shoved = v[0] != 0.0,
            "blind" => o.blind = v[0] != 0.0,
            "taken" => o.taken = v[0] as u8,
            "played" => o.played = v[0] != 0.0,
            "follow" => o.follow = [v[0] as usize, v.get(1).map_or(o.follow[1], |x| *x as usize)],
            "ring" => o.ring = (v[0] != 0.0).then(|| Ring::of(self.e, o.c)),
            "healths" if v[0] != 0.0 => assert!(o.healths.is_some(), "no tables of the health pads, or they were put out before"),
            "healths" => o.healths = None,
            "heals" if v[0] != 0.0 => assert!(o.heals.is_some(), "no table of the heals, or it was put out before"),
            "heals" => o.heals = None,
            "closing" if v[0] != 0.0 => assert!(o.closing.is_some(), "no table of closing, or it was put out before"),
            "closing" => o.closing = None,
            "cooling" if v[0] != 0.0 => assert!(o.cooling.is_some(), "no table of cooling, or it was put out before"),
            "cooling" => o.cooling = None,
            "icy" => o.icy = o.icy.take().filter(|_| v[0] != 0.0),
            "pads" => o.pads = o.pads.take().filter(|_| v[0] != 0.0),
            "here" => o.paid.here = v[0],
            "share" => o.paid.share = [v[0], v[1]],
            "guard" => o.guard = v[0],
            "plan" => o.plan = v[0] as usize,
            "answer" => o.answer = [v[0], v[1]],
            "struck" => o.strikes_ahead = v[0] != 0.0,
            "blast" => o.later_frosts = Some(v[0]).filter(|x| *x >= 0.0),
            "ends" => {
                let n = |k: usize| v[k] as i32;
                self.ends = v[7] != 0.0;
                self.exact = Exact::counting(self.e, Counted { left: [n(0), n(1), n(2), n(3), n(4)], pads: n(5), unit: n(6), places: None });
            }
            "solver" => self.solver = v[0] as u32,
            "unlisted" => self.unlisted = v[0] != 0.0,
            "saves" => self.shares.dash = [v[0], v[1]],
            "ahead" => self.shares.ahead = v[0],
            "mark" => self.shares.mark = v[0],
            "like" => self.shares.like = v[0],
            "guess" => self.turns = v[0] as usize,
            "met" => self.met = v[0],
            "lines" => (self.lines, self.shares.further, self.onward) = (v[0] as u32, v[1], v.get(2).map_or(0, |x| *x as i32)),
            "press" => o.press = v[0],
            "walk" => o.walk = v[0] != 0.0,
            "deep" => o.deep = v[0] as usize,
            "uses" => o.uses = [v[0], v[1], v[2], v[3]],
            _ => panic!("no switch {k}"),
        }
    }

    /// Fighter `x` of `s`, with the other where `s` has it. The exact solver gets `secs` seconds and `threads` cores.
    pub fn turn(&self, s: &State, x: usize, secs: f64, threads: usize) -> Option<Played> {
        let ((found, ahead), (exact, took)) = std::thread::scope(|sc| {
            let exact = sc.spawn(|| self.judge(s, x, secs, threads));
            let further = sc.spawn(|| self.further(s, x));
            let (mut found, ms) = self.ahead(s, x, threads);
            let further = further.join().unwrap();
            let of = |way| further.iter().find(|f| f.0 == way).map(|f| f.1);
            found.iter_mut().flat_map(|t| &mut t.list).for_each(|w| w.further = of((w.go, w.attack)).or(of(ELSE)).unwrap_or(0.0));
            ((found, ms), exact.join().unwrap())
        });
        Some(self.join(s, x, found?, exact.as_ref(), [ahead, took]))
    }

    /// What the exact solver says, and the milliseconds it took.
    pub fn judge(&self, s: &State, x: usize, secs: f64, threads: usize) -> (Option<Judged>, f64) {
        let t0 = Instant::now();
        let ask = |s: &State, ticks: u32| {
            let ends = self.ends.then(|| self.o.ends(self.e, s, x, ticks as usize));
            let places = ends.as_ref().map(|t| Places::new(t, s, x, self.exact.unit()));
            self.exact.ask(s, x, &Ask { ticks, secs: secs - t0.elapsed().as_secs_f64(), threads, attacks: true, places: places.as_ref(), ..Default::default() })
        };
        let (mut found, mut deep) = (ask(s, EXACT.min(self.solver)), EXACT.min(self.solver));
        // (a tick more at a time, for as long as it gets through in time)
        let whole = |a: &Answer| a.attacks.iter().flatten().flatten().all(|r| r.exact);
        for ticks in deep + 1..=self.solver.max(self.frost(s, x).unwrap_or(0)) {
            let Some(more) = ask(s, ticks).filter(whole) else { break };
            (found, deep) = (Some(more), ticks);
        }
        let without = [x, 1 - x].map(|i| {
            let mut n = *s;
            n.fighters[i].cd_dash = n.fighters[i].cd_dash.max(deep as i32 + 1);
            (self.shares.dash != [0.0; 2] && found.is_some() && n.fighters[i].cd_dash != s.fighters[i].cd_dash).then(|| ask(&n, deep)).flatten()
        });
        let found = found.map(|as_is| Judged { as_is, without, ticks: deep });
        (found, t0.elapsed().as_secs_f64() * 1e3)
    }

    /// The worth of `s` over `ticks` ticks by the exact solver, and by it with its shortcuts off (`Exact::plainly`).
    pub fn check(&self, s: &State, x: usize, ticks: u32, secs: f64) -> [Option<f32>; 2] {
        let ends = self.ends.then(|| self.o.ends(self.e, s, x, ticks as usize));
        let places = ends.as_ref().map(|t| Places::new(t, s, x, self.exact.unit()));
        let ask = Ask { ticks, secs, places: places.as_ref(), ..Default::default() };
        [self.exact.ask(s, x, &ask).map(|a| a.worth), self.exact.plainly(s, x, &ask)]
    }

    /// The weights of the other's move of this very turn.
    pub fn now(&self) -> &[f32] {
        &self.now
    }

    /// The likely turns of the one against fighter `x`, where they are guessed.
    pub fn theirs(&self, s: &State, x: usize) -> Option<Vec<(RawTurn, f32)>> {
        let g = self.guess.as_ref().filter(|_| self.turns > 0)?;
        Some(g.turns(&self.o, self.e, s, 1 - x, &near_waits(self.o.c.m), LIKELY, self.turns))
    }

    /// Everything the one against fighter `x` may do now, with the odds: as guessed, or by habit.
    pub fn odds(&self, s: &State, x: usize) -> Vec<(RawTurn, f32)> {
        match &self.guess {
            Some(g) => g.turns(&self.o, self.e, s, 1 - x, &near_waits(self.o.c.m), 1.0, usize::MAX),
            None => self.o.usual(self.e, s, x).iter().enumerate().map(|(go, p)| (turn_of(go), *p)).collect(),
        }
    }

    /// What `Search` makes of every way fighter `x` has, both going on turn after turn: points of a hundred games won, 50 a sure win. A way few lines went through counts as a bit
    /// worse than the position, the more so the fewer.
    pub fn further(&self, s: &State, x: usize) -> Vec<((usize, Option<usize>), f32)> {
        let Some(by) = self.mind().filter(|_| self.lines > 0) else { return Vec::new() };
        let (now, root): (f32, Vec<(RawTurn, u32, f32)>) = if self.onward > 0 {
            let t = Courses { e: self.e, c: self.o.c, mind: &by, ticks: self.onward, ends: true }.search(s, self.lines);
            (t.value(), t.root()[x].iter().map(|a| (a.turn, a.n, a.mean())).collect())
        } else {
            let mut search = match &self.net {
                Some(net) => Search::new(self.e, net, PvConfig { lead_at: 256, ..Default::default() }),
                None => Search::judged(self.e, &by, PvConfig::default()),
            };
            search.iterate(s, self.lines);
            (search.value(), search.root()[x].clone())
        };
        let now = if x == 0 { now } else { -now } - UNTRIED;
        let mut out: Vec<((usize, Option<usize>), u32, f32)> = Vec::new();
        for (t, n, won) in &root {
            let way = (crate::go_of(t), attack_of(t));
            match out.iter_mut().find(|o| o.0 == way) {
                Some(o) => (o.1, o.2) = (o.1 + n, o.2 + won * *n as f32),
                None => out.push((way, *n, won * *n as f32)),
            }
        }
        out.into_iter().map(|(way, n, sum)| (way, SURE * (sum + DOUBT * now) / (n as f32 + DOUBT))).chain([(ELSE, SURE * now)]).collect()
    }

    /// What the patterns of played games say of positions, where there are any.
    pub fn mind(&self) -> Option<ByPatterns<'_>> {
        Some(ByPatterns { l: self, judge: self.judge.as_ref()?, guess: self.guess.as_ref()?, near: near_waits(self.o.c.m) })
    }

    /// What the look many ticks ahead says, and the milliseconds it took.
    pub fn ahead(&self, s: &State, x: usize, threads: usize) -> (Option<Turn>, f64) {
        let t0 = Instant::now();
        let theirs = self.theirs(s, x);
        let mut found = turn(&self.o, self.e, s, x, &self.now, threads);
        if let (Some(p), Some(t), true) = (&self.patterns, &mut found, self.shares.like != 0.0) {
            let like = p.ways(&self.o, self.e, s, x, &t.list, &t.replies, theirs.as_deref());
            t.list.iter_mut().zip(like).for_each(|(w, l)| w.like = l);
            settle(&mut t.list, &self.shares);
        }
        (found, t0.elapsed().as_secs_f64() * 1e3)
    }

    /// Both together.
    pub fn join(&self, s: &State, x: usize, mut found: Turn, exact: Option<&Judged>, ms: [f64; 2]) -> Played {
        if let Some(all) = exact {
            let a = &all.as_is;
            for w in found.list.iter_mut() {
                let of = |a: &Answer| a.attacks[w.go][w.attack.map_or(0, |a| a + 1)].or(a.attacks[w.go][0].filter(|_| self.unlisted));
                let risk = of(a);
                // (what the position itself is worth less without the dash counts too: some way has to pay it)
                let then = all.without.each_ref().map(|b| Some(b.as_ref()?.worth - of(b.as_ref()?)?.gives));
                if let Some(now) = risk.map(|r| a.worth - r.gives) {
                    w.saves = [then[0].map_or(0.0, |x| now - x), then[1].map_or(0.0, |x| x - now)].map(|x| x.max(0.0));
                }
                (w.gives, w.mixed) = (risk.map(|r| (r.gives, r.turn, r.exact)), risk.map_or(0.0, |r| r.mixed));
            }
        }
        settle(&mut found.list, &self.shares);
        let turn = played(&self.o, self.e, s, x, &found.list[0], &found.replies);
        Played { turn, found, ms, ticks: exact.map_or(0, |a| a.ticks) }
    }

    /// What the end of a way out of the other's sight is worth to fighter `x`, for the route search (`Unseen::routes`). `power`: how long the other's power-up lasts.
    pub fn afar(&self, s: &State, x: usize, power: i32) -> Afar<'_> {
        Afar::new(&self.o, self.e, s, x, power)
    }

    /// What each move brings fighter `x`, out of the other's sight, by the two seeing each other after it. `there`: `Unseen::soon`.
    pub fn met(&self, s: &State, x: usize, there: &[(P, Wait, f32)]) -> [f32; GOS] {
        match self.patterns.as_ref().filter(|_| self.met != 0.0) {
            Some(p) => p.met(&self.o, self.e, s, x, there).map(|hp| self.met * hp),
            None => [0.0; GOS],
        }
    }

    /// The ticks until the last frost of the other's goes off that would hit fighter `x` where it stands, or one of ours near the other.
    fn frost(&self, s: &State, x: usize) -> Option<u32> {
        let at = |i: usize| s.fighters[i].pos;
        let on = |a: &&Area| if a.owner as usize == x { chebyshev(a.pos, at(1 - x)) <= a.radius + OURS_NEAR } else { chebyshev(a.pos, at(x)) <= a.radius && self.e.map.in_blast(a.pos, a.radius, at(x)) };
        s.areas().iter().filter(on).map(|a| (a.explodes_tick - s.tick + 1).max(1) as u32).max()
    }

    /// What every layer said, as a line for the record.
    pub fn record(&self, s: &State, x: usize, p: &Played) -> Value {
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let name = |a: Option<usize>| a.map(|a| &self.e.rules.attacks[a].name);
        let side = |i: usize| {
            let f = &s.fighters[i];
            json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "power": if f.power_until >= s.tick { f.power_until - s.tick + 1 } else { 0 } })
        };
        let usual = self.o.usual(self.e, s, x);
        let ways: Vec<Value> = p.found.list.iter().map(|w| {
            json!({ "go": go_name(w.go), "attack": name(w.attack), "aim": w.aim, "total": round(w.total()), "tactics": round(w.tactics), "nudge": round(w.nudge), "like": round(w.like), "further": round(w.further), "ours": round(w.ours), "theirs": round(w.theirs),
                "gives": w.gives.map(|g| round(g.0)), "mixed": round(w.mixed), "saves": w.saves.map(round), "gives exactly": w.gives.map(|g| g.2), "start": w.start.is_some(),
                "usual": (usual[w.go] * 1e4).round() / 1e4, "habit": p.found.habit.iter().find(|q| q.0 == w.go).map(|q| (q.1 * 1e4).round() / 1e4) })
        }).collect();
        json!({ "tick": s.tick, "seat": x, "us": side(x), "them": side(1 - x), "mode": format!("{:?}", p.found.mode), "ways": ways,
            "played": { "go": go_name(crate::go_of(&p.turn)), "attack": name(attack_of(&p.turn)) }, "ms": p.ms.map(|m| m.round()), "exact ticks": p.ticks,
            "table, gun, push, frost": self.o.parts(self.e, s, x).map(|side| side.map(round)) })
    }
}
