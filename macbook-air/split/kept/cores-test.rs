//! `crate::cores`: how many of our bots are in a match, counted across processes.
use marshal::cores::{left, now, playing};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Not a test of its own: the other processes of the one below, this same program run again.
#[test]
fn another_bot() {
    let Some(path) = std::env::var_os("CORES_TEST_FILE") else { return };
    let path = path.to_string_lossy().to_string();
    for line in std::io::stdin().lock().lines() {
        match line.unwrap().as_str() {
            "play" => println!("\nplaying {}", playing(&path).unwrap()),
            "leave" => {
                left();
                println!("\nleft")
            }
            _ => return,
        }
    }
}

struct Bot(Child, ChildStdin, BufReader<std::process::ChildStdout>);
impl Bot {
    fn start(path: &str) -> Bot {
        let mut c = Command::new(std::env::current_exe().unwrap()).args(["--exact", "another_bot", "--nocapture"]).env("CORES_TEST_FILE", path).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (i, o) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
        Bot(c, i, o)
    }
    fn say(&mut self, word: &str, want: &str) -> String {
        writeln!(self.1, "{word}").unwrap();
        loop {
            let mut l = String::new();
            assert!(self.2.read_line(&mut l).unwrap() > 0, "it ended");
            if l.starts_with(want) {
                return l.trim().to_string();
            }
        }
    }
}

#[test]
fn counts_the_bots_in_a_match() {
    let path = std::env::temp_dir().join(format!("cores-test-{}", std::process::id())).to_string_lossy().to_string();
    // no file named: always as many as asked for; a file that cannot be made: one
    assert_eq!((now("", 6, 3), now("/no/such/folder/cores", 6, 3)), (3, 1));
    let mut bots: Vec<Bot> = (0..4).map(|_| Bot::start(&path)).collect();
    assert_eq!((playing(&path), now(&path, 6, 3)), (Some(1), 3));
    assert_eq!(bots[0].say("play", "playing"), "playing 2");
    assert_eq!((playing(&path), now(&path, 6, 3)), (Some(2), 3));
    assert_eq!(bots[1].say("play", "playing"), "playing 3");
    assert_eq!((playing(&path), now(&path, 6, 3)), (Some(3), 2));
    bots[2].say("play", "playing");
    // (again changes nothing)
    assert_eq!(bots[2].say("play", "playing"), "playing 4");
    assert_eq!(bots[3].say("play", "playing"), "playing 5");
    assert_eq!((playing(&path), now(&path, 6, 3)), (Some(5), 1));
    // a match that ends, and bots that die in the middle of one
    bots[0].say("leave", "left");
    assert_eq!(playing(&path), Some(4));
    for b in &mut bots[1..3] {
        b.0.kill().unwrap();
        b.0.wait().unwrap();
    }
    assert_eq!((playing(&path), now(&path, 6, 3)), (Some(2), 3));
    // we leave: the others no longer see us
    left();
    assert_eq!(bots[0].say("play", "playing"), "playing 2");
    // a look takes microseconds
    let t = std::time::Instant::now();
    for _ in 0..1000 {
        playing(&path).unwrap();
    }
    println!("{:?} a look", t.elapsed() / 1000);
    for b in &mut bots {
        let _ = b.0.kill();
        let _ = b.0.wait();
    }
    let _ = std::fs::remove_file(&path);
}
