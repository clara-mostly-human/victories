#!/bin/bash
# run.sh KIT WHICH STARTS LINES FIRST THREADS   the bot that stays out of wall pushes against today's bot on columns, each game from another start.
#   KIT: a folder on this machine's own disk for the program and the results (about 3 GB for the build)
#   WHICH: all (wall pushes, shots and frost at the price they had on the ladder), shots (shots and frost only), price (wall pushes only),
#      strict (moves that are not sure are ruled out: lost 1-36) or same (today's bot against itself)
#   LINES: 0: by the clock, 450 ms a move as on the ladder, with the GPU search; else so many lines a move, on the older search
#      (the longer clock that needs counts as other rules, which the GPU search refuses)
#   FIRST: the first start's number, another one for every run
# Program: claude/project-thread-hnkz84 of the repository, checked out in KIT/src; network: isolation/scout/columns-21-g100.json, copied to KIT/net/columns-21.json.
# One result line and both sides' damage go to KIT/WHICH-LINES-FIRST.txt, the games to KIT/WHICH-LINES-FIRST/ (send both back to this folder).
set -e
K=$(cd "$1" && pwd); which=$2; starts=$3; lines=$4; first=$5; threads=${6:-2}
cd "$K/src/field-marshal" && cargo build --release -p marshal --bin arena
python3 - "$K" "$which" "$lines" <<'P'
import json, sys
kit, which, lines = sys.argv[1], sys.argv[2], int(sys.argv[3])
b = json.load(open(f'{kit}/src/fleet/playbooks/isolation.json'))['default']
c = dict(b, **b['maps']['columns-21'])
c.pop('maps')
c.update(tree_pv_dir=f'{kit}/net', tree_pv_gpu_dir=f'{kit}/net', tree_iters=lines, tree_pv_wander=1e-9)
if sys.platform != 'darwin':
    c = {k: v for k, v in c.items() if not k.startswith(('tree_pv_gpu', 'tree_pv_flow', 'tree_pv_flight'))}
json.dump(dict(c, tree_pv_wander_seed=2), open(f'{kit}/B-{lines}.json', 'w'), indent=1)
json.dump(dict(c, tree_pv_wander_seed=1, **{'strict': {'stay_out': True}, 'price': {'stay_out_price': 0.01}, 'shots': {'shot_price': 0.01, 'air_price': 0.01},
    'all': {'stay_out_price': 0.01, 'shot_price': 0.01, 'air_price': 0.01}, 'same': {}}[which]), open(f'{kit}/A-{which}-{lines}.json', 'w'), indent=1)
P
out="$K/$which-$lines-$first"
clock=1; [ "$lines" = 0 ] || clock=20
ARENA_TWINS=0 ARENA_THINK=1 ARENA_CLOCK=$clock ARENA_MAPS=columns-21 ARENA_REPLAYS="$out" ./target/release/arena --a "$K/A-$which-$lines.json" --b "$K/B-$lines.json" --pairs "$starts" --seed "$first" --threads "$threads" > "$out.txt" 2> "$out.log"
tail -8 "$out.txt"
