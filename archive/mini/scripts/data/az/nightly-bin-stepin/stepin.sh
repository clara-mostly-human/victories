#!/bin/sh
# stepin.sh THREADS SEEDBASE STARTS.az: ONE open-map nightly cycle with a step-in opponent (coordinator
# Dec 20 15:45Z). Same recipe as nightly.sh's arena-21 cycle (n0 the live wide arena net, the day's loss
# starts at share 0.5, 3,200 lines, wander 0.000001, known 2, the learner line, taskpolicy -b) with one
# change: a generation is 100 pairs of self-play plus 100 pairs against the learner's own current playbook
# as fighter B under the training-only rule ARENA_STEPIN=B ARENA_STEPIN_P=0.27 (only fighter A teaches).
# 5 generations or 12:00Z, the usual screen v live at 32 and 200 lines (reject only under 45% at both),
# out/arena-21-DATE-stepin.json, push. No following cycle.
MAP=arena-21; T=${1:-3}; SB=${2:-1360000}; ST=$3
V=/Volumes/Projects/victris/data/az; NB=$V/nightly-bin-stepin; H=$V/nightly-$MAP-stepin; R=/Volumes/Projects/victris
PAUSE=$HOME/Projects/victris/data/run/batch.pause; TPL=$V/scratch-adm2/tpl.json
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b/nightly-$MAP-stepin
mkdir -p $H/out $H/live
log() { echo "$(date -u +%F' '%H:%M:%SZ) $*" >> $H/nightly.log; }
waitpause() { while [ -e "$PAUSE" ]; do sleep 30; done; }
cp $R/field-marshal/models/pv/$MAP.json $H/live/$MAP.json
book() { # book NETDIR LINES WANDERSEED OUT
  python3 -c "
import json,sys; d=json.load(open('$TPL')); d.update(tree_pv_dir=sys.argv[1], tree_iters=int(sys.argv[2]), tree_ms=9000, tree_pv_wander=0.000001, tree_pv_wander_seed=int(sys.argv[3]), tree_pv_corner_shots=True, tree_pv_wall_shots=True, tree_pv_corner_maps=['columns-21','pillars-21']); json.dump(d, open(sys.argv[4],'w'), indent=1)" "$@"; }
pct() { sed -n 1p $1 | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$"; }
D=$(date -u +%Y%m%d-%H%M); run=n$D
mkdir -p $H/$run; cp $R/field-marshal/models/pv/$MAP.json $H/$run/n0.json
echo "$run $MAP 3200 100 5 0" > $H/plan.txt; echo "$T" > $H/threads; echo "$ST 0.5" > $H/setup
echo 2 > $H/$run/known; echo 0.000001 > $H/$run/wander
echo '"tree_pv_fog_ticks": 10, "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"]' > $H/$run/learner
echo "100 self ARENA_STEPIN=B ARENA_STEPIN_P=0.27" > $H/$run/opponents.txt
taskpolicy -b nice -n 15 env AZ=$H BIN=$NB LIVE=$H/live PAUSE=$PAUSE SEEDBASE=$SB NOBASE=1 sh $NB/fogloop.sh >> $H/run.log 2>&1 < /dev/null &
LP=$!; echo $LP > $H/loop.pid; log "step-in cycle ($run): fogloop pid $LP on $T threads (taskpolicy -b), seeds $SB+1000g, starts $ST share 0.5, 100 self-play pairs + 100 pairs v self under ARENA_STEPIN=B ARENA_STEPIN_P=0.27, n0 sha $(shasum -a 256 $H/$run/n0.json | cut -c1-12)"
noon=$(date -u -j -f "%Y-%m-%d %H:%M:%S" "$(date -u +%Y-%m-%d) 12:00:00" +%s); [ $(date -u +%s) -ge $((noon-1800)) ] && noon=$((noon+86400))
while [ $(date -u +%s) -lt $noon ] && [ ! -s $H/$run/n5.json ] && [ ! -e $H/STOP ]; do sleep 60; done
pkill -P $LP 2>/dev/null; kill $LP 2>/dev/null; sleep 2; pkill -f "$H/$run/d" 2>/dev/null
g=$(ls $H/$run/n*.json | sed 's/.*\/n//; s/\.json$//' | sort -n | tail -1)
log "step-in cycle: loop stopped at generation $g"
[ "$g" -ge 1 ] || { log "step-in cycle: no new net"; exit 0; }
X=$H/$run/screen; mkdir -p $X/net; cp $H/$run/n$g.json $X/net/$MAP.json
for L in 32:500 200:250; do l=${L%:*}; pr=${L#*:}; book $X/net $l 1 $X/a$l.json; book $H/live $l 2 $X/b$l.json; waitpause
  env ARENA_MAPS=$MAP ARENA_CLOCK=20 taskpolicy -b nice -n 15 $NB/arena --pairs $pr --seed 992000 --threads $T --a $X/a$l.json --b $X/b$l.json > $X/v$l.txt 2>&1 < /dev/null; done
s32=$(pct $X/v32.txt); s200=$(pct $X/v200.txt); DAY=$(date -u +%Y-%m-%d)
log "step-in cycle screen n$g v live: $(sed -n 1p $X/v32.txt) at 32 lines; $(sed -n 1p $X/v200.txt) at 200 lines"
if [ $(echo "$s32 < 45 && $s200 < 45" | bc) -eq 1 ]; then log "step-in cycle: n$g rejected (under 45% at both)"; exit 0; fi
OUT=$H/out/$MAP-$D-stepin.json; cp $H/$run/n$g.json $OUT
Q=$W/$P/$D; mkdir -p $Q; cp $H/$run/n$g.json $Q/$MAP.json; cp $X/v32.txt $X/v200.txt $H/$run/score.txt $H/$run/opponents.txt $Q/; cp $H/$run/gen*.o1.txt $Q/ 2>/dev/null
( cd $W && git add $P/$D && git commit -q -m "nightly $MAP $DAY step-in

n$g: 100 self-play pairs + 100 pairs v self under ARENA_STEPIN=B ARENA_STEPIN_P=0.27 a generation; screen v live $s32% at 32 lines, $s200% at 200

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  log "$(git rev-parse --short HEAD): nightly $MAP $DAY step-in pushed; net at $OUT sha $(shasum -a 256 $OUT | cut -c1-12)" )
