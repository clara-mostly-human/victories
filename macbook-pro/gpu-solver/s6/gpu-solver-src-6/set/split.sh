#!/bin/zsh
# split.sh [N ...]: the 108 positions at 4 ticks, by the CPU solver alone on all cores (10), then by
# the GPU with two feeding threads on slow cores and N CPU solvers beside it (0 4 6 8). The
# CPU solvers have the same tables, take from the easy end of the list and hand a position to the
# GPU after 20 s.
cd ${0:A:h}
if [ -z "$NOCPU" ]; then
  rm -f runs/cpu10.jsonl; t=$(date +%s)
  ../field-marshal/target-gpu/release/grow3 --list g5.txt --ticks all108h.txt --ticks-order 1 --maxdist 6 --max 4 --bound 1 --slabs 0 --vs songbirdx_com --one-bits 25 --near-bits 24 --entries 6000000 --budget ${CPUBUDGET:-120} --threads ${THREADS:-10} --out runs/cpu10.jsonl > /dev/null 2> runs/cpu10.err
  echo "CPU solver alone, ${THREADS:-10} threads: $(( $(date +%s) - t )) s"
  python3 compare.py gpu-108.jsonl runs/cpu10.jsonl
fi
for b in ${@:-0 4 6 8}; do
  for k in ${=b}; do ./run.sh split$k --beside $k --beside-qos 25 --beside-budget 20; python3 who.py split$k; done
done
