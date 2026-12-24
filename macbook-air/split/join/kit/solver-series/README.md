# Two series: the exact solver beside v11's GPU search

Sources and settings only, no built program. The Air plays seeds 312 to 360; use 400 and up here.

## Build
In a clone of the repo of its own, at the commit the patch belongs to:

    git checkout -b solver-series 4d29c1064
    gunzip -c solver-beside-gpu-search.patch.gz | git apply --index
    cd field-marshal && cargo build --release -p marshal --bin arena
    cargo test --release -p marshal --lib --test hidden --test unseen     # 24, 5 and 3 tests

## Playbooks
`@SMALL@` is the directory of the small networks for the processor, `@BIG@` that of the live 512 x 256 ones for the GPU. The Air's files:

    c166c66b...  BIG/arena-21.json      72dbd02c...  SMALL/arena-21.json
    f4862899...  BIG/columns-21.json    b42094e7...  SMALL/columns-21.json
    a886da8b...  BIG/pillars-21.json    c28f47ee...  SMALL/pillars-21.json      (shasum -a 256)

    for n in v11 v12 own8p hid3k; do sed "s#@SMALL@#$SMALL#; s#@BIG@#$BIG#" $n.json.in > $n.json; done

An unknown playbook key is ignored without a word, so take these with this program only.

- `v11`: spy-master's v11 as it was. `v12`: with track_unseen.
- `own8p`: v11 and the solver on one more core; it refuses only our own turns, from 8 hp on over both of its last two depths, in sight
  and out of sight; pads, power-up and zone counted beyond its ticks (store_guide_end 1).
- `hid3k`: v12, tree_pv_fog_timers, track_shot_origin, and the solver only while the opponent is out of sight; it refuses our own turns that
  cost 3 hp or more, added up over the guesses by their weights.

## Play
450 ms a move on both sides. Each game wants two fast cores and about 1.3 GB.

    ./series.sh /path/to/arena 400 420 h4:v12:hid3k e3:own8p:v11      # two games at once
    touch stop                                                        # ends it after the running pair

## Count
The letter after the name is the solver's side:

    python3 -I both.py h4:B
    python3 -I both.py e3:A

The lines `SOLVER` in out/*.txt say how deep the solver got (turns by ticks: 0, 1, 2, ...), on how many turns it refused some of ours and
how many it changed. Over about 10% of the turns at 0 ticks the machine is too busy. The lines `CHANGED` have each changed turn with the
true position; `guided --grade 6 v11.json LIST OUT` (cargo build --bin guided; LIST: those lines without the word) says what each
gives up exactly.
