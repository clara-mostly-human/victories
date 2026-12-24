#!/bin/zsh
# cpu.sh NAME THREADS: the CPU solver of the same program on the same positions, for comparison
cd ${0:A:h}
rm -f runs/$1.jsonl; t=$(date +%s)
../field-marshal/target-gpu/release/grow3 --list g5.txt --all-ticks ${STEP:-10} --maxdist 6 --max ${MAX:-4} --bound 1 --slabs 0 --vs songbirdx_com --one-bits 23 --entries 6000000 --budget ${BUDGET:-60} --threads $2 --out runs/$1.jsonl > /dev/null 2> runs/$1.err
echo EXIT $? "$(wc -l < runs/$1.jsonl) positions in $(( $(date +%s) - t )) s"
python3 compare.py cpu-108.jsonl runs/$1.jsonl
