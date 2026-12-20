#!/bin/sh
# nightly.sh MAP THREADS SEEDBASE: the daily loop on one map (coordinator 18:01Z, Mike 17:37Z "fix the HOW").
# A cycle:
#   1. losses: every game foot-soldier or field-marshal lost on MAP in the last 24 hours (fleet.db, read
#      only), replays taken from the corpus branch (data/corpus-remote, origin/corpus: the GitHub
#      workflow's fetches; no ladder HTTP from the Mac)
#   2. starts: true-state positions cut from them by `traps --kinds every` (tick 15, then every 15
#      ticks, up to 10 ticks before the end)
#   3. lessons: fogloop.sh, the arena-w recipe (3,200 lines, 200 pairs a generation, wander 0.000001,
#      known 2, learner fog ticks 10 with the live cover-shot keys), half the lesson games from the starts
#      and half from the spawns. n0 = a net the ladder has accepted (coordinator Dec 20 12:16Z): the live
#      net of the map, unless nightly-MAP/out/accepted.json exists, then that file. A cycle never starts
#      from the previous cycle's unverified net.
#   4. at 12:00Z, or after 5 generations if sooner: the newest net is screened against the live net
#      (32 lines 500 pairs, 200 lines 250 pairs, drawn openings); rejected if under 45% at both.
#      Otherwise it is copied to nightly-MAP/out/MAP-DATE.json for the scouts' net swap (not run
#      here) and pushed with its screen to p5v4la ("nightly MAP DATE")
#   5. the next cycle starts again from the accepted net (step 3) with that day's losses.
# Batch work: taskpolicy -b (efficiency cores) and nice 15; every step waits while the pause file exists.
# Stops before the next cycle when nightly-MAP/STOP exists.
MAP=$1; T=${2:-3}; SB=${3:-940000}
V=/Volumes/Projects/victris/data/az; NB=$V/nightly-bin; H=$V/nightly-$MAP; R=/Volumes/Projects/victris
PAUSE=/Users/clara/Projects/victris/data/run/batch.pause; TPL=$V/scratch-adm2/tpl.json
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b/nightly-$MAP
mkdir -p $H/out $H/losses $H/starts $H/live
log() { echo "$(date -u +%F' '%H:%M:%SZ) $*" >> $H/nightly.log; }
waitpause() { while [ -e "$PAUSE" ]; do sleep 30; done; }
[ -s $H/out/current.json ] || cp $R/field-marshal/models/pv/$MAP.json $H/out/current.json
cp $R/field-marshal/models/pv/$MAP.json $H/live/$MAP.json
book() { # book NETDIR LINES WANDERSEED OUT
  python3 -c "
import json,sys; d=json.load(open('$TPL')); d.update(tree_pv_dir=sys.argv[1], tree_iters=int(sys.argv[2]), tree_ms=9000, tree_pv_wander=0.000001, tree_pv_wander_seed=int(sys.argv[3]), tree_pv_corner_shots=True, tree_pv_wall_shots=True, tree_pv_corner_maps=['columns-21','pillars-21']); json.dump(d, open(sys.argv[4],'w'), indent=1)" "$@"; }
pct() { sed -n 1p $1 | grep -o "A scores [0-9.]*" | grep -o "[0-9.]*$"; }
cycle=0
while [ ! -e $H/STOP ]; do
  cycle=$((cycle+1)); D=$(date -u +%Y%m%d-%H%M); run=n$D
  # 1. losses
  git -C $R/data/corpus-remote fetch -q origin corpus 2>> $H/nightly.log
  sqlite3 $R/data/fleet.db "select match_id from matches where map='$MAP' and bot in ('foot-soldier','field-marshal') and result='loss' and ended_ms > (strftime('%s','now')-86400)*1000;" > $H/losses/$D.ids
  mkdir -p $H/losses/$D; : > $H/losses/$D.list
  for id in $(cat $H/losses/$D.ids); do
    git -C $R/data/corpus-remote show origin/corpus:replays/$(echo $id | cut -c1-5)/$id.jsonl.gz > $H/losses/$D/$id.jsonl.gz 2>/dev/null && [ -s $H/losses/$D/$id.jsonl.gz ] && echo $H/losses/$D/$id.jsonl.gz >> $H/losses/$D.list || rm -f $H/losses/$D/$id.jsonl.gz
  done
  # 2. starts
  waitpause; $NB/traps --map $MAP --list $H/losses/$D.list --out $H/starts/$D.az --kinds every --every 15 --from 15 --tail 10 2> $H/starts/$D.txt
  log "cycle $cycle ($run): $(wc -l < $H/losses/$D.ids | tr -d ' ') losses in 24 h, $(wc -l < $H/losses/$D.list | tr -d ' ') replays in the corpus; $(cat $H/starts/$D.txt)"
  # 3. lessons
  mkdir -p $H/$run
  if [ -s $H/out/accepted.json ]; then N0=$H/out/accepted.json; else N0=$R/field-marshal/models/pv/$MAP.json; fi
  cp $N0 $H/$run/n0.json
  echo "$run $MAP 3200 200 5 0" > $H/plan.txt; echo "$T" > $H/threads; echo "$H/starts/$D.az 0.5" > $H/setup
  echo 2 > $H/$run/known; echo 0.000001 > $H/$run/wander
  echo '"tree_pv_fog_ticks": 10, "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"]' > $H/$run/learner
  rm -f $H/STOPLOOP
  taskpolicy -b nice -n 15 env AZ=$H BIN=$NB LIVE=$H/live PAUSE=$PAUSE SEEDBASE=$((SB+100000*(cycle-1))) NOBASE=1 sh $NB/fogloop.sh >> $H/run.log 2>&1 < /dev/null &
  LP=$!; echo $LP > $H/loop.pid; log "cycle $cycle: fogloop pid $LP on $T threads (taskpolicy -b), seeds $((SB+100000*(cycle-1)))+1000g, n0 $N0 sha $(shasum -a 256 $H/$run/n0.json | cut -c1-12)"
  # 4. until 12:00Z or 5 generations
  noon=$(date -u -j -f "%Y-%m-%d %H:%M:%S" "$(date -u +%Y-%m-%d) 12:00:00" +%s); [ $(date -u +%s) -ge $((noon-1800)) ] && noon=$((noon+86400))
  while [ $(date -u +%s) -lt $noon ] && [ ! -s $H/$run/n5.json ] && [ ! -e $H/STOP ]; do sleep 60; done
  pkill -P $LP 2>/dev/null; kill $LP 2>/dev/null; sleep 2; pkill -f "$H/$run/d" 2>/dev/null
  g=$(ls $H/$run/n*.json | sed 's/.*\/n//; s/\.json$//' | sort -n | tail -1)
  log "cycle $cycle: loop stopped at generation $g"
  [ "$g" -ge 1 ] || { log "cycle $cycle: no new net; next cycle from the same one"; continue; }
  X=$H/$run/screen; mkdir -p $X/net; cp $H/$run/n$g.json $X/net/$MAP.json
  for L in 32:500 200:250; do l=${L%:*}; pr=${L#*:}; book $X/net $l 1 $X/a$l.json; book $H/live $l 2 $X/b$l.json; waitpause
    env ARENA_MAPS=$MAP ARENA_CLOCK=20 taskpolicy -b nice -n 15 $NB/arena --pairs $pr --seed 992000 --threads $T --a $X/a$l.json --b $X/b$l.json > $X/v$l.txt 2>&1 < /dev/null; done
  s32=$(pct $X/v32.txt); s200=$(pct $X/v200.txt); DAY=$(date -u +%Y-%m-%d)
  log "cycle $cycle screen n$g v live: $(sed -n 1p $X/v32.txt) at 32 lines; $(sed -n 1p $X/v200.txt) at 200 lines"
  if [ $(echo "$s32 < 45 && $s200 < 45" | bc) -eq 1 ]; then log "cycle $cycle: n$g rejected (under 45% at both); next cycle from the same net"; continue; fi
  cp $H/$run/n$g.json $H/out/$MAP-$D.json; cp $H/$run/n$g.json $H/out/current.json
  Q=$W/$P/$D; mkdir -p $Q; cp $H/$run/n$g.json $Q/$MAP.json; cp $X/v32.txt $X/v200.txt $H/$run/score.txt $H/starts/$D.txt $Q/; cp $H/losses/$D.ids $Q/losses.txt
  ( cd $W && git add $P/$D && git commit -q -m "nightly $MAP $DAY: n$g from $(wc -l < $H/losses/$D.list | tr -d ' ') losses, screen v live $s32% at 32 lines, $s200% at 200

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    log "$(git rev-parse --short HEAD): nightly $MAP $DAY pushed; scout net at $H/out/$MAP-$D.json" )
done
log "stopped by STOP"
