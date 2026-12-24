#!/bin/bash
# again.sh: a match that ended because the GPU gave no answer goes back in line with the games it had left (first in line); ends with mend4.sh
cd /Users/me/Projects/victris/scratch/mend
while pgrep -f '^/bin/bash ./mend4.sh$' > /dev/null; do
  for e in $(grep -l 'gave no answer' four/mend-*.err 2>/dev/null); do b=$(basename $e .err); f=${b##*-}; m=${b#mend-}; m=${m%-*}; h=$(grep -c ^GAME four/$b.txt); end=$(( (f/10+1)*10 )); mv $e $e.crash; n=$((f+h))
    echo "$(date +%T) $m $f ended without an answer of the GPU after $h games"; [ $n -lt $end ] && { [ $h -eq 0 ] && mv four/$b.txt four/$b.txt.crash; (echo "$m $n $((end-n))"; cat left) > left.x && mv left.x left; }; done
  sleep 3
done
