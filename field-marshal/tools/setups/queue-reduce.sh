#!/bin/bash
# setup4: winning positions, any map (--map) boiled down to setups (thread "Find winning setups on columns"), program /mnt/project-files/setups/kit
# --in IN --out OUT --max TICKS --least HP --slack HP (1000: every setup is held to --least, not to what its position is worth)
while [ $# -gt 1 ]; do case $1 in --in) in=$2 ;; --out) out=$2 ;; --max) n=$2 ;; --map) export MAP=$2 ;; --least) hp=$2 ;; --slack) k=$2 ;; esac; shift 2; done
K=/mnt/project-files/setups/kit; S=/mnt/project-files/solver-race/costly/seven/jobs; D=$PWD/work/setup4; mkdir -p "$D"
grep -qm1 avx512_vbmi /proc/cpuinfo && B=bin-64ee1e7b1 || B=bin-64ee1e7b1-old
get() { (exec 9> "$D/lock"; flock 9; [ -e "$D/$2" ] && exit; cp "$1" "$D/$2.part" && chmod +x "$D/$2.part" && mv "$D/$2.part" "$D/$2"); [ -e "$D/$2" ] || exit 1; }
get "$K/reduceq3.py" reduceq3.py; get "$K/hitread2" hitread; get "$S/$B" $B
r=$D/run.$$; mkdir -p "$r"; python3 -I "$D/reduceq3.py" "$n" "$in" "$r/out" "$D/hitread" "$D/$B" "$r" "$hp" 1 "${k:-1.5}"; e=$?
[ $e = 0 ] && cp "$r/out" "$out"; rm -rf "$r"; exit $e
