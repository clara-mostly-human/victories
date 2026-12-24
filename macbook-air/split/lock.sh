#!/bin/zsh
# lock.sh NAME CMD...: CMD while holding the Air's timing lock (waits for it up to 100 s), output in out/NAME.txt
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; L=/tmp/victris-timing; name=$1; shift
for i in {1..200}; do mkdir $L 2>/dev/null && break; sleep 0.5; [[ $i == 200 ]] && { echo "no turn" > out/$name.txt; exit 9; }; done
trap 'rmdir $L 2>/dev/null' EXIT INT TERM HUP
{ date +%T; "$@"; date +%T; } > out/$name.txt 2>&1
echo done >> out/$name.txt
