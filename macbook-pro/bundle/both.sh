#!/bin/bash
# both.sh [13]: training stopped (its games are kept), the chip check, with 13 also gsp13 over gsp12 (build, check, 4 minutes of speed; back to gsp12 when its check is wrong), then the training with 160 games
S=/Users/me/Projects/victris/scratch; . $S/env.sh; say() { echo "$(date +%T) $*"; }; cd $S/gsp11 || exit 1; H="$S/gsp11/field-marshal/target/release"
[ -e $S/bundle/check-done ] || { ./run.sh stop | tail -1; say "training stopped"; $S/bundle/check.sh; touch $S/bundle/check-done; }
if [ "${1:-}" = 13 ]; then ./run.sh stop | tail -1; echo 0 > $S/seven/queue/most; (cd $S/seven/queue; ./yield-some.sh 9); say "gsp13"
  tar xzf $S/gsp13.tgz -C $S/gsp11; nice -n 5 ./run.sh build; nice -n 5 ./m1max.sh build; : > mem13.log
  ( ./m1max.sh check > check13.print 2>&1; tail -1 check13.print | grep -q '^24 games with all that is hidden made up anew: byte for byte the same' && ! grep -q 'FAILED\|panicked\|[1-9][0-9]* failed' check13.print && [ $(grep -c '^test result: ok' check13.print) -ge 4 ] && [ -x $H/ownplay ] || { echo "CHECK NOT RIGHT" > speed13.print; exit 1; }
    echo "== $(date +%T) speed" > speed13.print; GAMES=160 ./m1max.sh speed >> speed13.print 2>&1; echo "exit $?" >> speed13.print ) & t=$!; w=0; k=0; bad=0
  while kill -0 $t 2>/dev/null; do sleep 1; k=$((k+1)); l=$(sysctl -n kern.memorystatus_vm_pressure_level); [ $l -gt 1 ] && w=$((w+1)) || w=0
    [ $((k%10)) -eq 0 ] && p=$(pgrep -f "^$H" | head -1) && [ -n "$p" ] && echo "$(date +%T) $(top -l 1 -pid $p -stats mem | tail -1), $(memory_pressure -Q | sed -n 's/.*percentage: //p') free" >> mem13.log
    if [ $w -ge 2 ]; then say "macOS warns: the measuring ends"; c=$(pgrep -P $t); kill $t $c; pkill -f "^$H"; break; fi; done
  wait $t; x=$?; cat check13.print speed13.print | cut -c1-400
  if grep -q 'CHECK NOT RIGHT' speed13.print; then say "gsp13's check is wrong: back to gsp12"; tar xzf $S/gsp12.tgz -C $S/gsp11; nice -n 5 ./run.sh build; fi
fi
GAMES=160 ./run.sh; (nohup $S/gsp1/mem.sh >> $S/gsp1/mem.log 2>&1 &); echo 1 > $S/seven/queue/most; say "training on again"; say "both.sh over"
