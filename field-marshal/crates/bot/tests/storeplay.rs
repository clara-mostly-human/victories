//! The bot plays from the store: a miss is solved, saved and written down; the next time the
//! position comes up, also mirrored, the stored answer is played.

use marshal::policy::Playbook;
use marshal::storeplay::{ask, STATS};
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::state::FState;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// The two tests count in the same places: one after the other.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn near(e: &Engine) -> State {
    let mut s = e.new_match(7);
    let c = e.map.center;
    s.fighters[0].pos = [c[0] - 1, c[1] + 4];
    s.fighters[1].pos = [c[0] + 2, c[1] + 5];
    s
}

#[test]
fn a_miss_is_solved_once_and_then_looked_up() {
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    std::env::set_var("VICTRIS_STORE_SALT", "1");
    std::env::set_var("VICTRIS_STORE_BITS", "16");
    let dir = std::env::temp_dir().join(format!("storeplay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at = |n: &str| dir.join(n).to_string_lossy().to_string();
    let e = Engine::shipped("arena-21");
    let s = near(&e);
    let pb = Playbook { store_play: true, store_own: at("own.store"), store_misses: at("misses.jsonl"), store_miss: "solve".into(), store_solve_ms: 60_000, store_depth: 2, ..Playbook::default() };
    let before = STATS.hit[2].load(Relaxed);
    let hits = || STATS.hit[2].load(Relaxed) - before;

    let first = ask(&e, &s, 0, 7, &pb, None).expect("solved");
    assert_eq!((first.note, hits()), ("solve", 0));
    let again = ask(&e, &s, 0, 7, &pb, None).expect("stored");
    assert_eq!((again.note, hits()), ("store", 1));
    assert_eq!(first.turn, again.turn);
    assert!((first.worth - again.worth).abs() < 1e-4);

    // the other fighter's side of the same position was stored with it, at the opposite worth
    let other = ask(&e, &s, 1, 7, &pb, None).expect("stored");
    assert_eq!(other.note, "store");
    assert!((first.worth + other.worth).abs() < 1e-4);

    // the open map's mirror image is the same position
    let mut m = s;
    for f in m.fighters.iter_mut() {
        f.pos[0] = 2 * e.map.center[0] - f.pos[0];
    }
    let mirrored = ask(&e, &m, 0, 7, &pb, None).expect("stored");
    assert_eq!(mirrored.note, "store");
    assert!((first.worth - mirrored.worth).abs() < 1e-4);

    let misses = std::fs::read_to_string(at("misses.jsonl")).unwrap();
    assert_eq!(misses.lines().count(), 1, "one miss, one line: {misses}");
    let line: serde_json::Value = serde_json::from_str(misses.lines().next().unwrap()).unwrap();
    assert_eq!((line["tick"].as_i64(), line["solved"].as_i64()), (Some(0), Some(2)));

    // too far apart, or with nothing in the store and the search asked for: not ours to answer
    let mut far = s;
    far.fighters[1].pos = [e.map.center[0] + 8, e.map.center[1] + 5];
    assert!(ask(&e, &far, 0, 7, &pb, None).is_none());
    let bare = Playbook { store_play: true, store_miss: "net".into(), ..Playbook::default() };
    assert!(ask(&e, &s, 0, 7, &bare, None).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Mike's shot mask: a position with shots in the air is played from the answer without them, the shots laid on top.
#[test]
fn a_position_with_shots_is_played_from_the_one_without() {
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    std::env::set_var("VICTRIS_STORE_SALT", "1");
    std::env::set_var("VICTRIS_STORE_BITS", "16");
    let dir = std::env::temp_dir().join(format!("storelaid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at = |n: &str| dir.join(n).to_string_lossy().to_string();
    let e = Engine::shipped("arena-21");
    // the opponent's shot is on its way, past us or at us
    let ranged = e.rules.attack_index("ranged").unwrap();
    let on_its_way = |far: i32, ticks: usize| {
        let mut s = near(&e);
        s.fighters[1].pos[0] += far;
        let shot = RawTurn::IDLE.with_attack(ranged, s.fighters[0].pos);
        for t in 0..=ticks {
            e.step(&mut s, &[RawTurn::IDLE, if t == 0 { shot } else { RawTurn::IDLE }]);
        }
        s.fighters.iter_mut().for_each(|f| f.state = FState::Idle);
        s
    };
    let hurts = |s: &State| s.n_projectiles > 0 && marshal::shotmask::costs(&e, s, 0, 2).iter().any(|c| *c > 0);
    let s = (0..8).flat_map(|far| (0..6).map(move |ticks| (far, ticks))).map(|(far, ticks)| on_its_way(far, ticks)).find(hurts).expect("a shot in the air that costs some move");
    let bare = marshal::laidon::without(&s, false);
    let solving = Playbook { store_play: true, store_own: at("bare.store"), store_miss: "solve".into(), store_solve_ms: 60_000, store_depth: 2, ..Playbook::default() };
    ask(&e, &bare, 0, 7, &solving, None).expect("solved without the shot");

    let looking = Playbook { store_play: true, store_path: at("bare.store"), store_miss: "net".into(), store_depth: 2, ..Playbook::default() };
    let costs = marshal::shotmask::costs(&e, &s, 0, 2);
    assert!(costs.iter().any(|c| *c > 0), "the shot costs some move: {costs:?}");
    let said = ask(&e, &s, 0, 7, &looking, None);
    if let Some(l) = &said {
        assert_eq!(l.note, "store-laid");
        // (nothing is known of what the other moves give up, so only a solved turn that the shot leaves alone is played)
        assert_eq!(costs[marshal::shotmask::slot(&l.turn)], 0);
    }
    // the mask off: not in the store
    assert!(ask(&e, &s, 0, 7, &Playbook { store_mask: false, ..looking }, None).is_none());
    assert!(said.is_some(), "a solved turn that the shot leaves alone: {costs:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
