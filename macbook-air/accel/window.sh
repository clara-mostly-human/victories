#!/bin/zsh
# window.sh NAME CMD...: takes the timing lock, waits for other timing runs, freezes the store fill,
# runs CMD (at most 140 s), and lets the fill go on whatever happens
setopt NO_BG_NICE
cd /Users/me/Projects/victris/accel
F=/Users/me/Projects/victris/fill; L=/tmp/victris-timing; name=$1; shift
echo "waiting" > out/$name.state
other() { ps -axo stat,command | grep -E "grow3|gpubench" | grep -v "grep\|zsh\|fill/grow3-" | grep -qv "^T" }
q=0
until (( q >= 4 )) && mkdir $L 2>/dev/null; do if other; then q=0; else (( q++ )); fi; sleep 0.5; done
trap '$F/resume.sh; rmdir $L 2>/dev/null' EXIT INT TERM HUP
$F/pause.sh; sleep 1
echo "running $(date +%T)" > out/$name.state
ps -axo pcpu,command -r | sed -n 2,4p | cut -c1-90 > out/$name.others
"$@" > out/$name.txt 2>&1 & job=$!
( sleep 140; kill $job ) >/dev/null 2>&1 & stop=$!
clash=0
while kill -0 $job 2>/dev/null; do other && clash=1; sleep 0.5; done
wait $job; echo "done rc=$? clash=$clash $(date +%T)" > out/$name.state
kill $stop 2>/dev/null
