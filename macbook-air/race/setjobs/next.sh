#!/bin/zsh
# after the 21 frost jobs: file 54 on the fast cores; when the setup jobs are done too, some of it on the slow cores
unsetopt bgnice; cd ${0:A:h}
while pgrep -f "frost.py in/frost.txt" > /dev/null; do sleep 1; done
echo "$(date +%T) the 21 frost jobs ended"
python3 -I frost2.py in/frost54.txt in/none.jsonl > frost54.log 2>&1 & F=$!
while pgrep -f "work2.py in/rest.q" > /dev/null; do sleep 1; done
echo "$(date +%T) setups ended"; echo "4 5 $(cut -d' ' -f3- slots)" > slots
wait $F; echo "$(date +%T) file 54 ended"
