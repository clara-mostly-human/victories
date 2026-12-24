#!/bin/zsh
# polite.sh NAME CMD...  waits until no solver run or build is going, runs CMD in its own
# process group, and kills and restarts it if one begins (so nobody's timings are spoiled,
# and none of ours are). Output: out/NAME.txt ; state: out/NAME.state
cd /Users/me/Projects/victris/accel
name=$1; shift
busy() { [[ -e hold ]] && return 0; pgrep grow3 >/dev/null && return 0; [[ -n $LOOSE ]] && return 1; for r in $(pgrep -x rustc); do ps -o command= -p $r | grep -q "accel/target" || return 0; done; return 1 }
tries=0
while true; do
  echo "waiting" > out/$name.state
  q=0
  while (( q < 3 )); do if busy; then q=0; else (( q++ )); fi; sleep 0.5; done
  (( tries++ ))
  echo "running try $tries $(date +%T)" > out/$name.state
  python3 -c 'import os,sys; os.setpgid(0,0); os.execvp(sys.argv[1], sys.argv[1:])' "$@" > out/$name.txt 2>&1 &
  pid=$!
  hit=0
  while kill -0 $pid 2>/dev/null; do
    if busy; then hit=1; kill -TERM -$pid 2>/dev/null; sleep 0.2; kill -KILL -$pid 2>/dev/null; break; fi
    sleep 0.4
  done
  wait $pid; rc=$?
  if (( hit == 0 )); then echo "done rc=$rc try $tries $(date +%T)" > out/$name.state; exit $rc; fi
  (( tries >= 40 )) && { echo "gave up after $tries" > out/$name.state; exit 99; }
done
