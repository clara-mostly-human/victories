#!/bin/bash
# when the 60 columns games are looked at: if they go on to 100, the match is stood still first for what waits in between/
cd /Users/me/Projects/victris/scratch/match
until grep -q 'c2.jsonl is' match13.out; do sleep 2; pgrep -f '[.]/match13[.]sh' > /dev/null || exit 1; done
if grep -q 'c2.jsonl is not clear' match13.out; then
  until pgrep -x matchgpu > /dev/null; do sleep 1; done
  sleep 3; ./pause-now.sh > pause-now.out 2>&1
fi
echo "done $(date +%T)"
