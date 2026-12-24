#!/bin/zsh
# cpurun.sh MAP FILE OUT BUDGET THREADS [TICKS]: the CPU solver over a list of positions
unsetopt bgnice; cd /Users/me/Projects/victris/race
bin/fed/grow3-wave71 --list /dev/null --ticks /dev/null --maxdist 99 --bound 1 --ties 1 --growth 1 --entries 1500000 --one-bits 22 --near-bits 22 --pairs 0 --positions $1=$2 --max ${6:-5} --budget $4 --threads $5 --out $3 > $3.err 2>&1
