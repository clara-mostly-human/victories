#!/bin/zsh
# run.sh NAME [options]: the GPU solver on the 108 positions to MAX ticks (4); one line of
# figures, then its worths against the CPU solver's (cpu-108.jsonl) and earlier GPU runs.
# MILLS: feeding threads (2). QOS: 9 slow cores only, 25 any core, before other programs.
cd ${0:A:h}
n=$1; shift; rm -f runs/$n.jsonl; m=${MILLS:-2}
MILL_LOG=1 ../field-marshal/target-gpu/release/grow3 --list g5.txt --ticks ${LIST:-all108h.txt} --ticks-order 1 --maxdist 6 --max ${MAX:-4} --bound 1 --slabs 0 --vs songbirdx_com --one-bits ${ONES:-25} --near-bits ${NEAR:-24} --entries 6000000 --budget ${BUDGET:-1200} --mills $m --mill-qos ${QOS:-9} --mill-trust 1000 --mill-solves ${SOLVES:-32} --mill-mem $((2700*m+3000)) --mill-duos $((8192/m)) --mill-misses $((32768/m)) --mill-most $((262144/m)) --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err; tail -1 runs/$n.err
python3 figures.py $n; python3 compare.py cpu-108.jsonl runs/$n.jsonl; python3 compare.py gpu-108.jsonl runs/$n.jsonl
