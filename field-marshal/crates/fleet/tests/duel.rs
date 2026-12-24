//! The play test's referee: a whole game between two processes that speak the ladder's protocol, and what it says of it.

use fleet::duel::{duel, points, score, some_turn, Game, Side};
use victris_engine::dice::Rng;
use victris_engine::observe::View;
use victris_engine::state::Since;
use victris_engine::{shipped, Engine};

fn idle(args: &[&str]) -> Side {
    let mut all = vec!["mock-engine".to_string()];
    all.extend(args.iter().map(|a| a.to_string()));
    Side { program: env!("CARGO_BIN_EXE_fleet").into(), args: all, logs: None }
}

#[test]
fn two_that_stand_still_end_level_and_none_is_late() {
    let games = duel(&[idle(&["--think-ms", "0"]), idle(&["--think-ms", "0"])], 6, 3, 1, || {}, |_| {}).unwrap();
    assert_eq!(games.len(), 6);
    for g in &games {
        assert_eq!((g.score, g.did[0].late, g.did[1].late, g.did[0].refused), (0.5, 0, 0, 0), "{g:?}");
        assert!(g.ticks > 200, "the zone ends it: {g:?}");
    }
    assert_eq!(score(&games).0, 0.5);
}

#[test]
fn one_that_dies_loses_by_ten_turns_without_an_answer() {
    let games = duel(&[idle(&["--think-ms", "0"]), idle(&["--think-ms", "0", "--die-at", "3"])], 1, 1, 1, || {}, |_| {}).unwrap();
    assert_eq!((games[0].score, games[0].reason, games[0].did[1].late), (1.0, "disqualified", 10), "{games:?}");
}

#[test]
fn a_program_that_is_not_there_is_no_result() {
    let none = Side { program: "/nowhere/marshal".into(), args: vec![], logs: None };
    assert!(duel(&[none, idle(&[])], 2, 1, 1, || {}, |_| {}).is_err());
}

#[test]
fn the_games_of_a_pair_count_together() {
    let game = |seed, score| Game { map: "arena-21", seed, seat: 0, score, reason: "", ticks: 0, did: Default::default() };
    // each pair is level, so there is no doubt that the two are
    let level: Vec<Game> = (0..10).flat_map(|k| [game(k, 1.0), game(k, 0.0)]).collect();
    assert_eq!(score(&level), (0.5, 0.0));
    assert_eq!([&level[..], &level[..2], &[]].map(points), ["50.0% +-0.0 of 20 games", "50.0% of 2 games, too few to say how far off that is", "no games"]);
    let split: Vec<Game> = (0..10).flat_map(|k| [game(k, (k % 2) as f64); 2]).collect();
    let (mean, off) = score(&split);
    assert!(mean == 0.5 && off > 0.3, "{off}");
}

/// The frames are the ladder's: what the bot reads out of one is the view it was written from, at every tick of a game.
#[test]
fn an_observation_reads_back_as_it_was() {
    let mut seen = [0; 4];
    for name in shipped::MAP_NAMES {
        let e = Engine::shipped(name);
        for seed in 1..5 {
            let mut s = victris_engine::State { since: Since::NOBODY, ..e.new_match(seed) };
            let mut rng = Rng::new(77 + seed as u64);
            while s.result.is_none() {
                for f in 0..2 {
                    let v = View::from_state(&e, &s, f);
                    seen[0] += v.enemy.is_some() as u32;
                    seen[1] += !v.projectiles.is_empty() as u32;
                    seen[2] += !v.areas.is_empty() as u32;
                    seen[3] += v.me.power_ticks_left.is_some() as u32;
                    assert_eq!(View::from_json(&e, &v.to_json(&e)).unwrap(), v);
                }
                let turns = [0, 1].map(|f| some_turn(&e, &s, f, &mut rng));
                e.step(&mut s, &turns);
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 50), "too little of it was in these games: {seen:?}");
}
