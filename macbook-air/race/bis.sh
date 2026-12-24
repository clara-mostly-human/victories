#!/bin/zsh
# bis.sh BIN TFILE TAG: the positions of TFILE all together at 3 ticks; the line of g5112578 32
unsetopt bgnice; cd /Users/me/Projects/victris/race/seven; export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src} WAVE_THREADS=6
../bin/fed/$1 --list list.txt --ticks $2 --vs songbirdx_com --maxdist 99 --max ${D:-3} --wave 400 --one-bits 20 --threads 1 --out ../runs/bis_$3.jsonl --wave-check 0 --wave-nodes 1 --wave-lasts 0.6 --wave-plans 150 --wave-strips 2 --wave-asked 0.3 --wave-cells 30 --wave-misses 2 --wave-turns 40 --wave-todo 4 --wave-from 2 --wave-most ${MOST:-150} --wave-tries 2 --wave-eps 0.01 > ../runs/bis_$3.err 2>&1
grep '"g":"g5112578_65c2f2fd","' ../runs/bis_$3.jsonl | grep '"t":32'
