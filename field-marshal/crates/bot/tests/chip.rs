//! The bot program and the chip's router (`Playbook::chip_router`), over real pipes and a real
//! socket: what it says for each kind of turn, and that it plays on when nobody answers. The
//! frames are the first 82 ticks of a columns-21 game between two of our bots.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn frames() -> Vec<Value> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("frames/columns-82-ticks.jsonl.gz")[..]).read_to_string(&mut text).unwrap();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

struct Bot {
    child: Child,
    to: ChildStdin,
    from: BufReader<std::process::ChildStdout>,
    dir: PathBuf,
}

impl Bot {
    fn start(name: &str, sock: &Path, dir: PathBuf) -> Bot {
        let nets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
        let book = dir.join("book.json");
        std::fs::write(&book, json!({ "default": { "tree_ms": 25, "tree_pv_dir": nets, "tree_pv_nodes": 20000, "tree_pv_fog_ticks": 10, "chip_router": true } }).to_string()).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_marshal"))
            .args(["--bot", name, "--stdio", "--log-dir"])
            .arg(&dir)
            .arg("--playbooks")
            .arg(&book)
            .env("VICTRIS_CHIP_SOCK", sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (to, from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Bot { child, to, from, dir }
    }
    /// Sends a frame; the answer, and how long it took.
    fn ask(&mut self, frame: &Value) -> (Value, Duration) {
        let asked = Instant::now();
        writeln!(self.to, "{frame}").unwrap();
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        (serde_json::from_str(&line).unwrap(), asked.elapsed())
    }
    /// The match line of its log.
    fn match_line(&self) -> Value {
        let log = std::fs::read_dir(&self.dir).unwrap().flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|x| x == "jsonl")).unwrap();
        std::fs::read_to_string(log).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).find(|v| v["t"] == "match").unwrap()
    }
    fn stop(mut self) {
        drop(self.to);
        assert!(self.child.wait().unwrap().success());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chip-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_router_hears_what_each_turn_needs() {
    let dir = scratch("hears");
    let sock = dir.join("s");
    let listener = UnixListener::bind(&sock).unwrap();
    // a router that says half the GPU to every search, and stand still to every wait but each third
    let heard: Arc<Mutex<Vec<Value>>> = Default::default();
    let h = heard.clone();
    let router = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        let mut out = s.try_clone().unwrap();
        let mut waits = 0;
        for line in BufReader::new(s).lines() {
            let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
            if v["t"] == "think" {
                writeln!(out, "{}", json!({ "n": v["n"], "gpu": 0.5, "wave": 1.0, "out": 1, "ane": 4, "cores": 1, "ms": 1000 })).unwrap();
            }
            if v["t"] == "ponder" {
                waits += 1;
                let on = (waits % 3 == 0) as u8;
                writeln!(out, "{}", json!({ "n": v["n"], "gpu": on, "wave": on, "out": on, "ane": on, "cores": on, "ms": 1000 })).unwrap();
            }
            h.lock().unwrap().push(v);
        }
    });
    let mut bot = Bot::start("t", &sock, dir);
    let wait_for = |what: &str, t: &dyn Fn(&[Value]) -> bool| {
        let asked = Instant::now();
        while !t(&heard.lock().unwrap()) {
            assert!(asked.elapsed() < Duration::from_secs(10), "never heard: {what}; heard {:?}", heard.lock().unwrap());
            std::thread::sleep(Duration::from_millis(1));
        }
        std::mem::take(&mut *heard.lock().unwrap())
    };
    assert_eq!(wait_for("hi", &|h| h.len() == 1)[0]["bot"], "t");
    let (mut seen_at, mut kinds, mut kept) = (None, [0; 4], 0);
    for f in frames() {
        if f["type"] == "end" {
            writeln!(bot.to, "{f}").unwrap();
            wait_for("over", &|h| h.last().is_some_and(|v| v["t"] == "over"));
            continue;
        }
        let (answer, _) = bot.ask(&f);
        if f["type"] == "hello" {
            assert_eq!(answer["type"], "ready");
            let m = wait_for("the match, and rest", &|h| h.last().is_some_and(|v| v["t"] == "rest"));
            assert_eq!((&m[0]["t"], &m[0]["match"], &m[0]["map"]), (&json!("match"), &f["match_id"], &f["map_name"]));
            continue;
        }
        let tick = f["tick"].as_i64().unwrap();
        assert_eq!(answer["tick"], tick);
        // what comes after the turn: pondering or rest
        let said = wait_for("what it does after its turn", &|h| h.last().is_some_and(|v| v["t"] == "ponder" || v["t"] == "rest"));
        let seen = f["enemies"].as_array().is_some_and(|e| !e.is_empty());
        if seen {
            seen_at = Some(tick);
        }
        let lost = seen_at.map(|t| tick - t);
        // (a turn that the rules take from it, after a dash or stunned, is searched too while the other is in sight)
        let held_up = f["self"]["state"] != "idle";
        let searches = (seen || !held_up) && lost.is_some_and(|l| l <= 10);
        let names: Vec<&str> = said.iter().map(|v| v["t"].as_str().unwrap()).collect();
        // (a first "rest" can be left from the turn before: the wait went by with nothing to do)
        let names = if names.len() > 1 && names[0] == "rest" { &names[1..] } else { &names[..] };
        if !searches {
            // stunned with nobody in sight, or the opponent long out of sight and the hand-written rule plays
            assert_eq!(names, ["rest"], "tick {tick}");
            kinds[3] += lost.is_some_and(|l| l > 10) as u32;
            continue;
        }
        // (a search over guesses keeps no tree, so there is nothing to ponder on)
        assert_eq!(names, ["think", if seen { "ponder" } else { "rest" }], "tick {tick}");
        kinds[if held_up { 2 } else if seen { 0 } else { 1 }] += 1;
        let v = said.iter().find(|v| v["t"] == "think").unwrap();
        assert_eq!((v["tick"].as_i64(), v["seen"].as_bool(), v["lost"].as_i64(), v["most"].as_i64()), (Some(tick), Some(seen), lost, Some(1)));
        assert_eq!(v["hp"][0], f["self"]["hp"]);
        assert!(v["have"].as_u64().is_some());
        kept += (v["have"].as_u64() > Some(0)) as u32;
        // and what the search did in new lines, as it ends
        assert!(said.last().unwrap()["lines"].as_u64().unwrap() > 0, "tick {tick}");
        assert!(v["cap"].as_f64().unwrap() <= 25.0 && v["asked"] == 25.0);
        if seen {
            let (a, b) = (&f["self"]["pos"], &f["enemies"][0]["pos"]);
            let far = |k: usize| (a[k].as_i64().unwrap() - b[k].as_i64().unwrap()).abs();
            assert_eq!(v["away"], far(0).max(far(1)));
            assert_eq!(v["hp"][1], f["enemies"][0]["hp"]);
        } else {
            assert!(v.get("away").is_none());
        }
        assert!(v.get("gap").is_none_or(|g| (0.0..=1.0).contains(&g.as_f64().unwrap())));
    }
    assert!(kinds.iter().all(|k| *k > 0), "turns in sight, out of sight, held up in sight, by hand: {kinds:?}");
    let m = bot.match_line();
    assert!(kept > 0, "no turn went on from the one before");
    assert_eq!(m["chip"]["asked"], kinds[0] + kinds[1] + kinds[2]);
    assert!((0.45..0.9).contains(&m["chip"]["gpu"].as_f64().unwrap()), "{}", m["chip"]);
    bot.stop();
    router.join().unwrap(); // the bot's end closed the socket
}

#[test]
fn without_a_router_it_plays_as_ever() {
    let dir = scratch("alone");
    let sock = dir.join("nobody");
    let mut bot = Bot::start("t", &sock, dir);
    let mut times = Vec::new();
    for f in frames() {
        if f["type"] == "end" {
            writeln!(bot.to, "{f}").unwrap();
            let mut line = String::new();
            bot.from.read_line(&mut line).unwrap();
            assert!(line.contains("queue"));
            continue;
        }
        let (answer, took) = bot.ask(&f);
        if f["type"] == "observation" {
            assert_eq!(answer["tick"], f["tick"]);
            times.push(took);
        }
    }
    // (a test build takes far longer over its first searches than the 25 ms, router or not)
    times.sort();
    assert!(times[times.len() / 2] < Duration::from_millis(200), "half the turns took over {:?}", times[times.len() / 2]);
    let m = bot.match_line();
    assert_eq!((m["chip"]["gpu"].as_f64(), m["chip"]["router"].as_bool()), (Some(1.0), Some(false)));
    bot.stop();
}
