#!/bin/zsh
# run.sh NAME [options]: the GPU solver on the 108 positions, 1 to MAX ticks (4); one line of
# figures, then its worths against the CPU solver's (cpu-108.jsonl). STEP=20 gives 55 of them.
cd ${0:A:h}
n=$1; shift; rm -f runs/$n.jsonl
MILL_LOG=1 ../field-marshal/target-gpu/release/grow3 --list g5.txt --all-ticks ${STEP:-10} --maxdist 6 --max ${MAX:-4} --bound 1 --slabs 0 --vs songbirdx_com --one-bits 23 --entries 6000000 --budget ${BUDGET:-1200} --mills 1 --mill-mem 6000 --mill-qos 0 --mill-solves 32 --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err; tail -1 runs/$n.err
python3 figures.py $n; python3 compare.py cpu-108.jsonl runs/$n.jsonl; python3 compare.py gpu-108.jsonl runs/$n.jsonl
