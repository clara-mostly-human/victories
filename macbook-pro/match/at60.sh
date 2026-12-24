#!/bin/bash
# at 60 pillars games, looked at once: is 50% within the 95% margin? then the match ends there, else it goes on to 100
cd /Users/me/Projects/victris/scratch/match
until [ "$(cat p2.jsonl | wc -l)" -ge 60 ]; do sleep 2; pgrep -f '[.]/match11[.]sh' > /dev/null || exit 1; done
r=$(python3 -I matchsum.py p2.jsonl); echo "$(date +%T) pillars at 60: $r"
if echo "$r" | python3 -I -c "import re,sys; m=re.search(r'pairs: ([0-9.]+)% \+- ([0-9.]+)', sys.stdin.read()); sys.exit(0 if abs(float(m[1]) - 50) < float(m[2]) else 1)"; then
  touch p2.enough; echo "near level: the pillars match ends here"; pkill -x matchgpu
else echo "not near level: on to 100"; fi
