#!/bin/bash
# games.sh start|status|stop       For the thread "Fix the search's wasted computing time".
# Whole games on this Mac's GPU: the bot as it plays live (main with pull request 24, the playbook with the drawn move, live networks, 450 ms a move, kept tree) against the
# same bot with one commit more: a line of the search that finds no room is no longer thrown away. `fleet duel`: both are processes of their own, all three maps in turn, each
# start twice with the seats swapped. No ladder, no token, nothing is written outside this folder.
#   start    builds both bots (some minutes, the first time only), then plays in the background, two games at once. After a stop it goes on: finished games stay and count.
#   status   the score so far, what runs, how much memory
#   stop     ends everything within a second or two and keeps every finished game
# It stops by itself: when a look (every 20 games) decides it, at the latest after 120 games; when its programs together take more than 10 GB; and when macOS calls the
# memory critical. `score.py` has the limits of the looks, set before the first game.
cd "$(dirname "$0")" || exit 1
HERE=$PWD; T=$HERE/target
mine() { pgrep -f "$HERE/(new|old)/marshal|$HERE/fleet duel"; }
memory() { # GB of all of them, as macOS counts it (with what the GPU uses)
  for p in $(mine); do footprint -p "$p" 2>/dev/null | awk '/Footprint:/ { for (i = 1; i <= NF; i++) if ($i == "Footprint:") { x = $(i+1); u = $(i+2); print u ~ /GB/ ? x : u ~ /MB/ ? x / 1024 : 0; exit } }'; done | awk '{ s += $1 } END { printf "%.1f", s }'
}
build() {
  for who in old new; do
    [ -x $who/marshal ] && continue
    if [ $who = new ] && [ ! -e run/patched ]; then (cd src && patch -p2 < ../cure.patch) && touch run/patched || return 1; fi
    if [ $who = old ] && [ -e run/patched ]; then echo "the sources have the mend already: unpack them again" >&2; return 1; fi
    (cd src && CARGO_TARGET_DIR=$T cargo build --release --locked -p marshal -p victris-fleet) || return 1
    mkdir -p $who/playbooks && sed "s|@NETS@|$HERE/nets|" playbook.json > $who/playbooks/default.json
    [ $who = old ] && cp $T/release/fleet fleet
    cp $T/release/marshal $who/marshal
  done
}
end() { pkill -f "$HERE/fleet duel"; sleep 1; pkill -f "$HERE/(new|old)/marshal"; sleep 1; pkill -9 -f "$HERE/(new|old)/marshal|$HERE/fleet duel"; }
loop() {
  echo $$ > run/loop.pid
  k=$(ls run/games-*.jsonl 2>/dev/null | wc -l | tr -d ' '); k=$((k + 1))   # (other starts than before)
  "$HERE/fleet" duel "$HERE/new" "$HERE/old" --games 140 --at-once 2 --seed $k > run/games-$k.jsonl 2> run/games-$k.txt &
  p=$!; why="the duel ended by itself (run/games-$k.txt)"
  while kill -0 $p 2>/dev/null; do
    sleep 5
    if [ -e stop ]; then why="stopped by hand"; break; fi
    set -- $(python3 score.py 2>/dev/null | head -1)
    if [ "$3" != PLAYING ]; then why="decided"; break; fi
    if [ "$(memory | awk '{ print int($1) }')" -ge 10 ]; then why="over 10 GB"; break; fi
    if [ "$(sysctl -n kern.memorystatus_vm_pressure_level 2>/dev/null || echo 1)" = 4 ]; then why="macOS says memory is critical"; break; fi
  done
  end; echo "$(date '+%H:%M') $why: $(python3 score.py 2>/dev/null | head -1)" >> log.txt; rm -f run/loop.pid
}
runs() { [ -e run/loop.pid ] && kill -0 "$(cat run/loop.pid)" 2>/dev/null; }
case ${1:-status} in
  start) runs && { echo "plays already"; exit 0; }
    rm -f stop; mkdir -p run; build > run/build.txt 2>&1 || { tail -20 run/build.txt; exit 1; }
    nohup "$0" loop > /dev/null 2>> log.txt & sleep 2; echo "plays; the first games end after a few minutes" ;;
  loop) loop ;;
  status) runs && echo "plays, $(memory) GB" || echo "does not play"; python3 score.py; tail -2 log.txt 2>/dev/null; tail -2 "$(ls -t run/games-*.txt 2>/dev/null | head -1)" 2>/dev/null ;;
  stop) touch stop; for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do runs || break; sleep 1; done; end 2>/dev/null; echo "stopped"; python3 score.py ;;
esac
