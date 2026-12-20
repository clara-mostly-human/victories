# Answer key: start positions before a lead loss, our games v songbirdx_com

- Games: every corpus replay of foot-soldier or field-marshal v songbirdx_com (968 games, Dec 5–20; 320 arena, 325 columns, 323 pillars).
- Moment: a tick (5 or later) after which our hp lead (our hp less theirs) falls by 10 or more over the next 20 ticks. Only the first moment in each 20-tick stretch counts.
- Kind: five parts.
  - Distance band (chebyshev 0-2 / 3-4 / 5-7 / 8+).
  - Whether we see them.
  - Who is powered.
  - Guns ready, us then them (R = ready, S = spent).
  - The nearest pad that is up or comes up within 20 ticks, and who is nearer to it.
- `kinds.txt` has the 10 commonest kinds per map: count, mean lead drop, and rate (the share of all ticks of that kind that start such a drop).
- `answer-key-MAP-{train,held}.az` hold up to 30 positions of each top kind. Held or train is decided by game (sha1 of the file name), so no game is in both sets.
  - The format is azgen's GameLog (seed plus the turns up to the moment), as traps writes it, true state.
  - Use with `arena`: `ARENA_SETUP=... ARENA_SETUP_SHARE=1`.
- `positions.csv` indexes every position: map, kind, set, game, tick, lead drop, hp, their hp, distance.
- Made by `swings.rs` (engine bin: `--csv` per-tick state, `--pick` to cut) and `kinds.py`.
