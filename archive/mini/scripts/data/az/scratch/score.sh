#!/bin/sh
# score.sh: one generation's score against the live networks, on the same seeds every time.
#
#   sh data/az/scratch/score.sh MAP NET.json LABEL
#
# The learner (NET.json) and the live network (live/<map>.json, copied from main's
# field-marshal/models/pv) play 2*PAIRS games under the game's fog, both with the live
# playbook sized by lines, the learner as fighter A. Seeds start at 900000 every time, so two
# generations' scores compare game for game. One line is appended to <map>/score.txt.
#
# Settings (environment): LINES (3200), PAIRS (200), ARENA (the arena binary, bin/arena),
# EXTRA (more playbook keys for the learner only, e.g. '"tree_pv_aged": true', a JSON
# fragment without braces). Threads: the first line of data/az/scratch/threads (4).
# Every game is held while data/run/batch.pause exists (the fleet's load guard writes it).
H=${AZ:-/Volumes/Projects/victris/data/az/scratch}
PAUSE=${PAUSE:-/Volumes/Projects/victris/data/run/batch.pause}
map=$1; net=$2; label=${3:-$(basename "$net" .json)}
[ -n "$map" ] && [ -s "$net" ] || { echo "usage: score.sh MAP NET.json [LABEL]"; exit 2; }
LINES=${LINES:-3200}; PAIRS=${PAIRS:-200}; ARENA=${ARENA:-$H/bin/arena}
T=$(head -1 $H/threads 2>/dev/null | tr -cd 0-9); [ -n "$T" ] || T=4
D=$H/$map; W=$D/score-$label; mkdir -p $W/learner
cp "$net" $W/learner/$map.json
live='"tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10, "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_weigh": 0.0, "tree_pv_lead": 256, "tree_pv_nodes": 150000, "tree_pv_fog_maps": ["columns-21", "pillars-21"], "tree_pv_fog_ticks": 10'
book() { printf '{"name": "learned", "tree_ms": 9000, "tree_iters": %s, "tree_pv_ponder": 0, "tree_pv_dir": "%s", %s%s}\n' "$LINES" "$1" "$live" "$2"; }
book $W/learner "${EXTRA:+, $EXTRA}" > $W/a.json
book $H/live "" > $W/b.json
env ARENA_MAPS=$map ARENA_CLOCK=20 $ARENA --pairs $PAIRS --seed 900000 --threads $T --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null &
pid=$!
while kill -0 $pid 2>/dev/null; do
  if [ -e "$PAUSE" ]; then kill -STOP $pid 2>/dev/null; else kill -CONT $pid 2>/dev/null; fi
  sleep 5
done
wait $pid
grep -q "A scores" $W/eval.txt || { echo "$label: the scoring games failed ($W/eval.txt)" >> $D/score.txt; exit 1; }
echo "$label v live at $LINES lines, $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/score.txt
sed -n 1p $W/eval.txt
