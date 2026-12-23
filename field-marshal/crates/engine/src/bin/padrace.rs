//! padrace MAP NAME FILE..: who gets a pad that is full or fills in the next 12 ticks, and what the picture of a hidden opponent said of that. For each such pad in every turn in
//! which a side called NAME ("" for both sides) doesn't see the other: game and side, tick, 1 for a power pad, ticks until it fills, our turns to have it, how likely by the picture the
//! other needs less and as many (`Unseen::races`), how likely it is still there for us as the route search has it, the other's real turns to have it, who took it next
//! (0 we, 1 the other, 2 nobody), how many ticks on, our hp less the other's now and 25 ticks after that, and the turns until it really fills
//! (it may have been taken out of our sight).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::Event;
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::{can_see, View};
use victris_engine::replay::parse_replay;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let facts = &Facts::of_feet(e);
    let odds = std::fs::read(format!("{}/data/unseen-{}.f32", env!("CARGO_MANIFEST_DIR"), a[0])).unwrap();
    let t = &Tables::new(e, facts, odds.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| while let Some(f) = a[2..].get(next.fetch_add(1, Relaxed)) {
                let Some(r) = std::fs::read_to_string(f).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                let id = f.rsplit('/').next().unwrap().trim_end_matches(".jsonl");
                let (mut s, mut events, mut boards, mut taken) = (e.new_match(r.seed), Vec::new(), Vec::new(), Vec::new());
                for x in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    boards.push(s);
                    e.step_events(&mut s, &x.turns, &mut events);
                    taken.extend(events.iter().filter_map(|ev| if let Event::Pickup { fighter, pad, .. } = ev { Some((boards.len(), *pad as usize - 1, *fighter as usize - 1)) } else { None }));
                }
                boards.push(s);
                let mut out = String::new();
                for i in (0..2).filter(|i| a[1].is_empty() || r.bots[*i] == a[1]) {
                    let mut u = Unseen::new(t);
                    let ahead = |k: usize| { let f = &boards[k.min(boards.len() - 1)].fighters; f[i].hp - f[1 - i].hp };
                    for (k, s) in boards[..boards.len() - 1].iter().enumerate() {
                        u.told(&View::from_state(e, s, i));
                        if can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                            continue;
                        }
                        let Some(races) = u.races() else { continue };
                        let it = &s.fighters[1 - i];
                        let stand = (t.m.tile_at(it.pos), t.near(it.cd_move, it.cd_dash, it.state != victris_engine::FState::Idle));
                        for (p, [ours, less, same, left]) in races.into_iter().enumerate() {
                            let full = u.pads[p].max(0);
                            if full > 12 {
                                continue;
                            }
                            let real = facts.turns_to(stand, e.map.pads[p].pos).max(full as usize);
                            let (who, on) = taken.iter().find(|x| x.0 > k && x.1 == p).map_or((2, 999), |x| ((x.2 != i) as i32, x.0 - k));
                            let power = (e.map.pads[p].kind == PadKind::Power) as u8;
                            out += &format!("{id}-{i}\t{}\t{power}\t{full}\t{ours}\t{less:.3}\t{same:.3}\t{left:.3}\t{real}\t{who}\t{on}\t{}\t{}\t{}\n", s.tick, ahead(k), ahead(k + 25), Facts::pad_clock(s, p));
                        }
                    }
                }
                print!("{out}");
            });
        }
    });
}
