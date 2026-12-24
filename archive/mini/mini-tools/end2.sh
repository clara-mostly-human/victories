#!/bin/sh
# ends my timing after round $1: kills the run (few.sh and its speed program), sums up. shock-trooper stays off until I bring it back
S=/private/tmp/claude-501/s/780094771699/scratchpad
while [ "$(grep -c ROUND $S/mend/few.log)" -lt $1 ]; do sleep 2; done
kill 13394; pkill -f "$S/speed-few"; date -u +"%T ended after $1 rounds"; sleep 2; python3 -I $S/fewsum.py | cut -c1-420
