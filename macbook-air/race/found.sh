#!/bin/zsh
# found.sh BIN MAP R: what WAVE_FOUND wrote (runs/prove.jsonl) solved again by the CPU
unsetopt bgnice; cd /Users/me/Projects/victris/race
bin/fed/$1 --list /dev/null --ticks /dev/null --positions $2=runs/prove.jsonl --max $3 --maxdist 99 --bound 1 --ties 1 --budget 24 --growth 10 --threads ${THREADS:-5} --entries 1000000 --one-bits 22 --near-bits 22 --pairs 0 --out runs/proved.jsonl > runs/proved.err 2>&1
python3 prove.py | cut -c1-900
