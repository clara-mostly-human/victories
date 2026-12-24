#!/bin/zsh
# when 80 setup jobs are left: the frost jobs on the 4 fast cores, the setup jobs six at once behind them (utility: they get the slow cores);
# when the frost jobs are done, the setup jobs get all ten
unsetopt bgnice; cd ${0:A:h}
while ! grep -q " ${LEFT:-80} wait\|^ALL" rest.log; do pgrep -f "work.py in/rest.q" > /dev/null || break; sleep 2; done
touch stop; echo "$(date +%T) stop"
while [ $(pgrep -f "kit/spreadq2.py" | wc -l) -gt 5 ]; do sleep 1; done
python3 -I frost.py in/frost.txt in/frost-kept.jsonl 4 > frost.log 2>&1 & F=$!
while pgrep -f "work.py in/rest.q" > /dev/null; do sleep 1; done
rm -f stop; echo 6 > together; echo "$(date +%T) six"
POLICY="taskpolicy -c utility" LIMIT=5.5 python3 -I work2.py in/rest.q 6 > rest2.log 2>&1 & R=$!
wait $F; echo "$(date +%T) frost ended"; echo 10 > together
wait $R; echo "$(date +%T) setups ended"
