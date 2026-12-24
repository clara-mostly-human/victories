#!/bin/zsh
# yield.sh NAME CMD...: runs CMD, and freezes it while anyone holds the timing lock or another solver runs
setopt NO_BG_NICE
cd /Users/me/Projects/victris/accel; name=$1; shift
"$@" > out/$name.txt 2>&1 & p=$!
echo "running $(date +%T)" > out/$name.state; held=0
while kill -0 $p 2>/dev/null; do
  if [[ -d /tmp/victris-timing ]] || ps -axo stat,command | grep -E "grow3|gpubench" | grep -v "grep\|zsh" | grep -qv "^T"; then
    (( held )) || { kill -STOP $p; held=1; echo "frozen $(date +%T)" > out/$name.state; }
  elif (( held )); then kill -CONT $p; held=0; echo "running $(date +%T)" > out/$name.state; fi
  sleep 0.2
done
wait $p; echo "done rc=$? $(date +%T)" > out/$name.state
