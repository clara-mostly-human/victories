#!/bin/bash
# twelve.sh: gsp12 in gsp11's folder: build, check, sweep, one after the other, with an eye on macOS's memory warnings. Starts no training.
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/gsp11 || exit 1; say() { echo "$(date +%T) $*"; }
echo 0 > $S/seven/queue/most; (cd $S/seven/queue; ./yield-some.sh 9)
nice -n 5 ./run.sh build; nice -n 5 ./m1max.sh build; : > mem12.log
( ./m1max.sh check > check12.print 2>&1; tail -1 check12.print | grep -q '^24 games with all that is hidden made up anew: byte for byte the same' && ! grep -q 'FAILED\|panicked\|[1-9][0-9]* failed' check12.print && [ $(grep -c '^test result: ok' check12.print) -ge 4 ] || { echo "CHECK NOT RIGHT" > sweep12.print; exit 1; }
  echo "== $(date +%T) sweep" > sweep12.print; ./m1max.sh sweep >> sweep12.print 2>&1; echo "exit $?" >> sweep12.print ) & t=$!; w=0; k=0
while kill -0 $t 2>/dev/null; do sleep 1; k=$((k+1)); l=$(sysctl -n kern.memorystatus_vm_pressure_level); [ $l -gt 1 ] && w=$((w+1)) || w=0
  [ $((k%10)) -eq 0 ] && p=$(pgrep -f "^$S/gsp11/field-marshal/target/release" | head -1) && [ -n "$p" ] && echo "$(date +%T) $(top -l 1 -pid $p -stats mem | tail -1), $(memory_pressure -Q | sed -n 's/.*percentage: //p') free" >> mem12.log
  if [ $w -ge 2 ]; then say "macOS warns: the measuring ends"; c=$(pgrep -P $t); kill $t $c; pkill -f "^$S/gsp11/field-marshal/target/release"; break; fi; done
say "gsp12 measured"
