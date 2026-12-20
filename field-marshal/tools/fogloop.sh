#!/bin/sh
# fogloop.sh: a network from nothing, taught by self-play in which each fighter sees only what
# it would see on the ladder. As batch work.
#
# What is different from the loop that made the live networks (azgen):
#   - the lesson games are played through the arena: each fighter decides from its own
#     tracker's view, so a hidden opponent is hidden from it (azgen shows both the true board);
#   - the network reads only what a fighter knows (playbook tree_pv_known, aztrain --known 1):
#     a hidden opponent as it was when last seen and the ticks since, in the lessons and at
#     every position inside the search;
#   - the learned search decides every tick, hidden or not (tree_pv_open, tree_pv_fog_ticks
#     600): no hand-written rule plays the hidden game, so the network is taught on it;
#   - both fighters may fire past a corner and off a wall at a fighter they cannot see
#     (tree_pv_corner_shots, tree_pv_wall_shots): a shot the game allows must be in the lesson
#     games for the network to learn what standing in its path costs;
#   - generation 0 is an untaught network (aztrain --blank), unless <name>/n0.json is put
#     there first: the loop then goes on from that network (say the live one, to teach it the
#     hidden game on top of what it knows; in sight the two readings are the same).
#
#   nice -n 15 sh tools/fogloop.sh > data/az/scratch/run.log 2>&1 &
#
# Everything is in AZ (default data/az/scratch of the Mac's workspace):
#   plan.txt   one line a run: NAME MAP LINES PAIRS GENS [SCORE_PAIRS]
#              a generation is 2*PAIRS lesson games at LINES lines a tick for both fighters,
#              GENS the last generation to make, SCORE_PAIRS (default 100) the pairs of scoring
#              games against the live setup (0: none); read again before every generation
#   threads    the number of threads (default 4), read before every generation
#   setup      optional, one line: FILE [SHARE]. A share of the lesson games (0.5 unless given)
#              start from a position out of FILE (the arena's ARENA_SETUP, made by `traps`: real
#              games replayed to just before a slam or a hit from out of sight, each tracker
#              watching; the replayed ticks teach nothing). {map} in FILE is replaced by the
#              map. Read before every generation, so it can be added to a running loop.
#   bin/       arena and aztrain (BIN=dir for another place); this script does not build
#   live/      the live networks, <map>.json (LIVE=dir for another place)
#   <name>/    n<g>.json the network after generation g, g<g>.az its lessons, gen<g>.txt the
#              lesson games' summary, train<g>.txt, eval<g>.txt the scoring games against the
#              live setup, base<g>.txt the same seeds against generation 0 under the learner's
#              own playbook (NOBASE=1: left out), trap<g>.txt that pairing with every game
#              begun in a trap (runs with a setup file), score.txt
#   <name>/learner  optional, one line: the learner's playbook members in place of the default
#              ("tree_pv_known": true, "tree_pv_open": true, "tree_pv_fog_ticks": 600,
#              "tree_pv_corner_shots": true, "tree_pv_wall_shots": true). With
#              "tree_pv_fog_ticks": 10 and no tree_pv_open the learner is the live setup read on
#              what it knows: the hand-written rule plays the long hidden stretches, as on the
#              ladder, and only the ticks the learned search decides teach.
#   <name>/known  optional, one line: aztrain's --known (1 unless given). 2 with a learner that
#              plays without tree_pv_known: its lessons are given on the positions it believed.
#   <name>/widen  optional, any content: the network is given every input there is now before
#              it is taught (aztrain --widen), for a run that starts from an older network
#              (<name>/n0.json). The live arena-21 network has 635 inputs: a pad's countdown
#              over 200 ticks, but not the two sharp ramps over its last 10 and 40 ticks. A
#              network from blank has them all anyway
#   <name>/deep   optional, one line: TICKS,LINES (say 24,20000). In the lesson games begun from a
#              setup position each search thinks LINES lines a decision for the first TICKS ticks
#              after the start, and the plan's size after (ARENA_SETUP_DEEP): the start was cut
#              for what happens in those ticks, so their lessons come from a search big enough
#              to find it. Needs an arena built with ARENA_SETUP_DEEP
#   <name>/roam           optional: the chance a tick (say 0.02) that a fighter out of sight sets
#                         out on a forced walk to a pad or to where it believes the other is
#                         (playbook tree_pv_roam), in the lesson games only. With
#                         "tree_pv_roam_seen": true in <name>/learner the walks to a pad are
#                         also made in sight (for the open map, where the fighters are in
#                         sight nine ticks in ten)
#   <name>/wide           optional: the even share at the root of the lesson games' searches
#                         (playbook tree_pv_wide; azgen, the earlier self-play, used 0.25).
#                         Without it the bot's play setting, 0.05: a turn the network was
#                         never shown is then hardly ever tried, so it is never learned
#   <name>/wander         optional: the share of drawn turns in the lesson games (WANDER,
#                         0.05 unless given; azgen used 0.25)
#   osetup     optional, one line: FILE [SHARE]: start positions (as `setup`) for the opponent
#              pieces only (share 1.0 unless given); the self-play pieces keep `setup`
#   <name>/opponents.txt  optional, one line each: PAIRS PLAYBOOK.json. That many more pairs of
#              lesson games a generation with the learner as fighter A against that playbook as
#              fighter B (a bot forced to one style, say); only the learner's turns teach.
#              In the playbook the text @LINES@ is replaced by the run's lines. PLAYBOOK `self`
#              is the learner's own current playbook. Anything after the playbook is put in
#              that piece's environment, so `100 self ARENA_STEPIN=B ARENA_STEPIN_P=0.27` is 100
#              pairs against the learner's own network forced to take the step-in shot at
#              about the rate songbird does (arena.rs `stepin_shot`).
#   STOP       stops before the next step
# Every step is stopped while the pause file exists (PAUSE; the fleet's load guard writes it).
#
# Lesson games carry a few random turns (tree_pv_wander, WANDER=0.05 unless given), with a
# different draw for each fighter, so that two copies of one bot do not play one game over and
# that the network meets positions it would not choose. The score is taken without them, on
# the same seeds every generation (900000), against the live setup with the live network:
# games compare seed for seed, and always start as a ladder game does. In the scoring games
# the learner's first 12 turns are still drawn from its search's shares (tree_pv_wander one in
# a million: the opening draw without the later random turns). Without that draw two
# deterministic bots play a handful of openings over and over: generation 7 of the first run
# "won" 25 of 200 with one 107-tick game played on 25 seeds, and 1 of 200 with the draw.
main() {
H=${AZ:-/Users/clara/Projects/victris/data/az/scratch}
PAUSE=${PAUSE:-/Users/clara/Projects/victris/data/run/batch.pause}
B=${BIN:-$H/bin}
LIVE=${LIVE:-$H/live}
echo "$(date -u +%H:%M:%SZ) fogloop.sh started (process $$) in $H"
while :; do
  ran=0
  n=$(grep -c "" $H/plan.txt 2>/dev/null || echo 0)
  i=1
  while [ $i -le ${n:-0} ]; do
    line=$(sed -n "${i}p" $H/plan.txt)
    i=$((i+1))
    case "$line" in ''|'#'*) continue ;; esac
    set -- $line
    [ $# -ge 5 ] || continue
    [ -e $H/STOP ] && { echo "stopped by STOP at $(date -u +%H:%M:%SZ)"; exit 0; }
    [ -x $B/arena ] && [ -x $B/aztrain ] || { echo "no programs in $B"; exit 1; }
    generation "$@" && ran=1
  done
  [ -e $H/STOP ] && { echo "stopped by STOP at $(date -u +%H:%M:%SZ)"; exit 0; }
  [ $ran -eq 1 ] || { [ -n "$ONCE" ] && exit 0; sleep 60; }
done
}

# Runs one command line (given as a string) and keeps it stopped while the pause file exists.
step() {
  sh -c "exec $1" < /dev/null &
  pid=$!
  while kill -0 $pid 2>/dev/null; do
    if [ -e "$PAUSE" ]; then kill -STOP $pid 2>/dev/null; else kill -CONT $pid 2>/dev/null; fi
    sleep 5
  done
  wait $pid
}

# A playbook sized by lines, with the network in the given directory.
#   learner  the learned search on every tick, on what the fighter knows; arguments after the
#            lines: the share of random turns and their seed
#   live     as the bot plays on the ladder
book() {
  kind=$1; dir=$2; lines=$3; wander=${4:-0}; seed=${5:-1}; roam=${6:-0}; wide=${7:-0}
  live='"tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10, "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_weigh": 0.0, "tree_pv_lead": 256, "tree_pv_nodes": 150000, "tree_pv_fog_maps": ["columns-21", "pillars-21"]'
  if [ $kind = learner ]; then
    own='"tree_pv_known": true, "tree_pv_open": true, "tree_pv_fog_ticks": 600, "tree_pv_corner_shots": true, "tree_pv_wall_shots": true'
    [ -s "$D/learner" ] && own=$(head -1 "$D/learner")
    more=$own', "tree_pv_wander": '$wander', "tree_pv_wander_seed": '$seed', "tree_pv_roam": '$roam', "tree_pv_wide": '$wide
  else
    more='"tree_pv_fog_ticks": 10'
  fi
  printf '{"name": "learned", "tree_ms": 9000, "tree_iters": %s, "tree_pv_dir": "%s", %s, %s}\n' "$lines" "$dir" "$live" "$more"
}

generation() {
  name=$1; map=$2; lines=$3; pairs=$4; gens=$5; spairs=${6:-100}
  D=$H/$name
  mkdir -p $D; cd $D || return 1
  T=4
  [ -s $H/threads ] && T=$(head -1 $H/threads | tr -cd 0-9)
  [ -n "$T" ] && [ "$T" -ge 1 ] || T=4
  setup=""
  if [ -s $H/setup ]; then
    set -- $(head -1 $H/setup)
    [ -n "$1" ] && setup="ARENA_SETUP=$1 ARENA_SETUP_SHARE=${2:-0.5}"
  fi
  # $H/osetup = FILE [SHARE]: start positions for the opponent pieces only (SHARE 1.0 unless given);
  # without it they start as the self-play pieces do (`setup`)
  osetup="$setup"
  if [ -s $H/osetup ]; then
    set -- $(head -1 $H/osetup)
    [ -n "$1" ] && osetup="ARENA_SETUP=$1 ARENA_SETUP_SHARE=${2:-1.0}"
  fi
  deep=""
  [ -s deep ] && [ -n "$setup" ] && deep="ARENA_SETUP_DEEP=$(head -1 deep | tr -cd '0-9,')"
  [ -s n0.json ] || step "$B/aztrain --blank --map $map --out $D/n0.json --seed ${SEED:-1} > blank.txt 2>&1"
  [ -s n0.json ] || { echo "no generation 0" >> score.txt; return 1; }
  p=$(ls n*.json 2>/dev/null | sed 's/^n//; s/\.json$//' | grep -E '^[0-9]+$' | sort -n | tail -1)
  g=$((p+1))
  t0=$(date +%s)
  mkdir -p d$p; cp n$p.json d$p/$map.json
  # the number: the network as it stands, without random turns, against the live setup
  if { [ $p -ge 1 ] || [ ! -e blank.txt ]; } && [ $spairs -ge 1 ] && [ ! -s eval$p.txt ] && [ -s $LIVE/$map.json ]; then
    book learner $D/d$p $lines 0.000001 > d$p/e.json
    book live $LIVE $lines > live.json
    step "env ARENA_MAPS=$map ARENA_CLOCK=20 $B/arena --pairs $spairs --seed 900000 --threads $T --a d$p/e.json --b live.json > eval$p.tmp 2>&1"
    grep -q "A scores" eval$p.tmp || { echo "n$p: the scoring games failed" >> score.txt; return 1; }
    mv eval$p.tmp eval$p.txt
    echo "n$p v live at $lines lines, $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p eval$p.txt | cut -c1-90)" >> score.txt
  fi
  # the second number: against generation 0 under the learner's own playbook, same seeds. The
  # live setup does not fire from out of sight; this opponent does whatever the learner does.
  if [ $p -ge 1 ] && [ $spairs -ge 1 ] && [ ! -s base$p.txt ] && [ -z "$NOBASE" ]; then
    mkdir -p d0; [ -s d0/$map.json ] || cp n0.json d0/$map.json
    book learner $D/d$p $lines 0.000001 > d$p/e.json
    book learner $D/d0 $lines 0.000001 2 > d0/base.json
    step "env ARENA_MAPS=$map ARENA_CLOCK=20 $B/arena --pairs $spairs --seed 900000 --threads $T --a d$p/e.json --b d0/base.json > base$p.tmp 2>&1"
    if grep -q "A scores" base$p.tmp; then
      mv base$p.tmp base$p.txt
      echo "n$p v n0, both as the learner plays, $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p base$p.txt | cut -c1-90)" >> score.txt
    fi
  fi
  # the third number, where the run has trap starts: the same pairing with every game begun
  # in a trap (each trap is played from both seats, so half the time the learner is the one
  # about to be slammed or shot from out of sight).
  if [ $p -ge 1 ] && [ $spairs -ge 1 ] && [ -n "$setup" ] && [ -s d0/base.json ] && [ ! -s trap$p.txt ]; then
    step "env ARENA_MAPS=$map ARENA_CLOCK=20 ${setup%% *} ARENA_SETUP_SHARE=1 $B/arena --pairs $spairs --seed 900000 --threads $T --a d$p/e.json --b d0/base.json > trap$p.tmp 2>&1"
    if grep -q "A scores" trap$p.tmp; then
      mv trap$p.tmp trap$p.txt
      echo "n$p v n0 from trap starts, $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p trap$p.txt | cut -c1-90)" >> score.txt
    fi
  fi
  [ $g -le $gens ] || return 1
  if [ ! -s g$g.az ]; then
    roam=0
    [ -s roam ] && roam=$(head -1 roam | tr -cd 0-9.)
    wide=0; wander=${WANDER:-0.05}
    [ -s wide ] && wide=$(head -1 wide | tr -cd 0-9.)
    [ -s wander ] && wander=$(head -1 wander | tr -cd 0-9.)
    book learner $D/d$p $lines $wander 1 ${roam:-0} ${wide:-0} > d$p/a.json
    book learner $D/d$p $lines $wander 2 ${roam:-0} ${wide:-0} > d$p/b.json
    rm -f g$g.tmp
    step "env ARENA_MAPS=$map ARENA_CLOCK=20 ARENA_AZ=$D/g$g.tmp $setup $deep $B/arena --pairs $pairs --seed $((7000+1000*g)) --threads $T --a d$p/a.json --b d$p/b.json > gen$g.txt 2>&1"
    [ -s g$g.tmp ] || { echo "generation $g: the games failed" >> score.txt; return 1; }
    # more lesson games against fixed opponents, where the run has a list of them
    if [ -s opponents.txt ]; then
      k=0
      while read -r op book_file oenv; do
        k=$((k+1))
        case "$op" in ''|'#'*) continue ;; esac
        if [ "$book_file" = self ]; then
          cp d$p/b.json d$p/o$k.json
        else
          [ -s "$book_file" ] || continue
          sed "s/@LINES@/$lines/g" "$book_file" > d$p/o$k.json
        fi
        step "env ARENA_MAPS=$map ARENA_CLOCK=20 ARENA_AZ=$D/g$g.tmp ARENA_AZ_TEACH=A $oenv $osetup $deep $B/arena --pairs $op --seed $((7000+1000*g+50*k)) --threads $T --a d$p/a.json --b d$p/o$k.json > gen$g.o$k.txt 2>&1"
      done < opponents.txt
    fi
    mv g$g.tmp g$g.az
  fi
  t1=$(date +%s)
  files=""; k=$g
  while [ $k -ge 1 ] && [ $k -gt $((g-5)) ]; do [ -s g$k.az ] && files="$files g$k.az"; k=$((k-1)); done
  # the first generation is taught from nothing (aztrain then starts every kind of turn at
  # its share of the visits); the later ones go on from the one before
  init="--init n$p.json"
  [ $p -eq 0 ] && [ -e blank.txt ] && init="--seed ${SEED:-1}"
  known=1
  [ -s known ] && known=$(head -1 known | tr -cd 0-9)
  widen=""
  [ -e widen ] && widen="--widen"
  step "$B/aztrain --known ${known:-1} --map $map $init $widen --out n$g.tmp --data $files --epochs 3 --batch 256 --lr 0.001 --eps 0.0001 --threads $T > train$g.txt 2>&1"
  [ -s n$g.tmp ] || { echo "generation $g: training failed" >> score.txt; return 1; }
  mv n$g.tmp n$g.json
  t2=$(date +%s)
  echo "   generation $g: $((2*pairs)) lesson games${setup:+ ($setup${deep:+ $deep})} ($((t1-t0)) s, training $((t2-t1)) s): $(sed -n 1p gen$g.txt | cut -c1-90)" >> score.txt
  echo "$(date -u +%H:%M:%SZ) $name generation $g done"
}

main "$@"; exit
