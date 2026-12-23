//! Lines of answers as the solver writes them (`grow3 --out`), and which position each of them is about.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use victris_engine::replay::parse_replay;
use victris_engine::{Engine, State};

/// A file, unpacked where its name ends in .gz.
pub fn bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    if p.extension().is_some_and(|x| x == "gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(p).output()?;
        return if out.status.success() { Ok(out.stdout) } else { Err(std::io::Error::other("cannot be unpacked")) };
    }
    std::fs::read(p)
}

/// Its lines of JSON.
pub fn lines(b: &[u8]) -> impl Iterator<Item = Value> + '_ {
    b.split(|c| *c == b'\n').filter_map(|l| serde_json::from_slice(l).ok())
}

/// A position's name in a list: its game and tick.
fn name(g: Option<&Value>, tick: Option<&Value>) -> Option<(String, i64)> {
    Some((g?.as_str()?.to_string(), tick?.as_i64()?))
}

/// The game's position at each tick.
fn played(path: &Path, engines: &[&'static Engine]) -> Option<(usize, Vec<State>)> {
    let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
    let i = engines.iter().position(|e| e.map.name == r.engine.map.name && e.rules.hash == r.engine.rules.hash && e.rules.legacy_pickups == r.engine.rules.legacy_pickups)?;
    let mut s = r.engine.new_match(r.seed);
    let mut all = vec![s];
    for t in r.ticks.iter() {
        if s.result.is_some() {
            break;
        }
        r.engine.step(&mut s, &t.turns);
        all.push(s);
    }
    Some((i, all))
}

/// Where the position of a line is found: in the line itself, among lists of positions (those given to `grow3 --situations`), or in
/// the games it names.
pub struct Places {
    pub engines: Vec<&'static Engine>,
    listed: HashMap<(String, i64), Value>,
    games: HashMap<String, PathBuf>,
    met: HashMap<String, Option<(usize, Vec<State>)>>,
}

impl Places {
    /// `lists`: files of positions; `games`: folders of games.
    pub fn new(lists: &[String], games: &[String]) -> Places {
        let engines = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| &*Box::leak(Box::new(Engine::shipped(m)))).collect();
        let games = games
            .iter()
            .flat_map(|d| std::fs::read_dir(d).expect("the folder of games").flatten())
            .filter_map(|f| Some((f.path().file_stem()?.to_str()?.to_string(), f.path())))
            .collect();
        let mut listed = HashMap::new();
        for f in lists {
            for v in lines(&bytes(Path::new(f)).expect("the list of positions")) {
                if let Some(n) = name(v.get("g"), v["state"].get("tick")) {
                    listed.insert(n, v);
                }
            }
        }
        Places { engines, listed, games, met: HashMap::new() }
    }

    /// The map (its place in `engines`), the position and the fighter that a line's answer is for; without its shots where the line
    /// says `no_shots`.
    pub fn of(&mut self, v: &Value) -> Option<(usize, State, usize)> {
        let its = name(v.get("g"), v["real_turn"].get("tick"));
        let of = v.get("state").is_some().then_some(v).or_else(|| self.listed.get(its.as_ref()?));
        let (i, mut s, x) = match of {
            Some(q) => {
                let i = self.engines.iter().position(|e| Some(e.map.name.as_str()) == q["map"].as_str())?;
                (i, crate::situation::from_json(self.engines[i], &q["state"])?, q.get("x"))
            }
            None => {
                let (g, t) = its?;
                let (i, all) = self.met.entry(g.clone()).or_insert_with(|| played(self.games.get(&g)?, &self.engines)).as_ref()?;
                (*i, *all.get(t as usize).filter(|s| s.tick as i64 == t)?, v.get("x"))
            }
        };
        if v.get("no_shots").and_then(Value::as_bool) == Some(true) {
            s.n_projectiles = 0;
        }
        Some((i, s, x.and_then(Value::as_u64).unwrap_or(0) as usize))
    }
}
