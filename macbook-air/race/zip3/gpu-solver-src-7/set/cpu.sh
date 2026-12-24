#!/bin/zsh
# cpu.sh LIST NAME THREADS [SECONDS]: the same list with the CPU solver, SECONDS (600) at most for each position
unsetopt bgnice; cd ${0:A:h}
/usr/bin/time ../field-marshal/target-gpu/release/grow3 --list /dev/null --ticks /dev/null --maxdist 99 --bound 1 --ties 1 --growth 1 --entries 1500000 --one-bits 22 --near-bits 22 --pairs 0 --positions ${MAP:-columns-21}=$1 --max ${TICKS:-5} --budget ${4:-600} --threads $3 --out runs/$2.jsonl > runs/$2.err 2>&1
grep real runs/$2.err; wc -l < runs/$2.jsonl
