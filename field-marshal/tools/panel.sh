#!/bin/sh
# panel.sh: one scoreboard for a candidate setup. Can a bot built only to beat it beat it?
#
#   BIN=<dir with arena> sh panel.sh NAME 'EXTRA' [MAP [LINES [PAIRS]]]
#
# NAME names the candidate (its files go to $OUT/NAME-MAP-LINES/). EXTRA is what the candidate
# adds to the live setup, as playbook members: '"tree_pv_corner_shots": true', or '' for the
# live setup itself (the base line every candidate is read against). A member given here wins
# over the live setup's own. MAP columns-21, LINES 800, PAIRS 200 unless given.
#
# Every line is 2*PAIRS games on the same seeds (SEED, 900000), sized by lines (ARENA_CLOCK),
# so two candidates are compared game for game and the same panel reads the same on any
# machine. A game set that is already there is not played again.
#
#   live       the candidate against the live setup                      (wanted: above 50%)
#   corner     the live setup with shots past a corner against it        (wanted: 50% or less)
#   cover      the live setup with shots from cover and shot tracking against it
#   truth      the live setup searching every hidden tick, told where the candidate really
#              stands, against it: what a perfect picture of it is worth
#   worst      the best of the three against it. A bot that cannot be exploited holds this
#              at a coin flip; the live setup on columns-21 at 800 lines stands at 69%.
#
# The three are the exploiters found so far, not all there are: a new way to beat the bot
# becomes a new line here, so that it is measured from then on and not found again by hand.
OUT=${OUT:-$(pwd)/panel}
B=${BIN:?BIN: the directory with the arena program}
NETS=${NETS:-$(cd "$(dirname "$0")/.." && pwd)/models/pv}
SEED=${SEED:-900000}
T=${THREADS:-4}
name=${1:?NAME}; extra=$2; map=${3:-columns-21}; lines=${4:-800}; pairs=${5:-200}
D=$OUT/$name-$map-$lines
mkdir -p $D/nets || exit 1
[ -s $D/nets/$map.json ] || cp $NETS/$map.json $D/nets/$map.json || exit 1

book() {
  live='"tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10, "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_weigh": 0.0, "tree_pv_lead": 256, "tree_pv_nodes": 150000, "tree_pv_fog_maps": ["columns-21", "pillars-21"], "tree_pv_fog_ticks": 10'
  printf '{"name": "learned", "tree_ms": 9000, "tree_iters": %s, "tree_pv_ponder": 0, "tree_pv_dir": "%s", %s%s}\n' "$lines" "$D/nets" "$live" "${1:+, $1}"
}
book "" > $D/live.json
book "$extra" > $D/cand.json
book '"tree_pv_corner_shots": true' > $D/corner.json
book '"tree_pv_blind_shots": true, "tree_pv_blind_spread": true, "track_shot_origin": true, "tree_pv_model_dir": "'$D/nets'"' > $D/cover.json
book '"tree_pv_fog_ticks": 600' > $D/truth.json

# play NAME A B [ENV]: fighter A's score over the game set, kept in NAME.txt
play() {
  if ! grep -q "A scores" $D/$1.txt 2>/dev/null; then
    env ARENA_MAPS=$map ARENA_CLOCK=20 $4 $B/arena --pairs $pairs --seed $SEED --threads $T --a $D/$2.json --b $D/$3.json > $D/$1.tmp 2>&1
    grep -q "A scores" $D/$1.tmp || { echo "$1: the games failed ($D/$1.tmp)"; return 1; }
    mv $D/$1.tmp $D/$1.txt
  fi
  sed -n 1p $D/$1.txt | sed 's/.*A scores \([0-9.]*\)%.*/\1/'
}
live=$(play live cand live) || exit 1
corner=$(play corner corner cand) || exit 1
cover=$(play cover cover cand) || exit 1
truth=$(play truth truth cand ARENA_ORACLE=A) || exit 1
worst=$(printf '%s\n%s\n%s\n' "$corner" "$cover" "$truth" | sort -n | tail -1)
echo "$name on $map at $lines lines, $((2*pairs)) games a line, seeds $SEED: against live $live% | against it: corner shots $corner%, shots from cover $cover%, told the truth $truth% | worst $worst%" | tee -a $OUT/panel.txt
