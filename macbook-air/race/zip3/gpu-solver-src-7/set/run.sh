#!/bin/zsh
# run.sh LIST NAME [options]: solves the starting positions of LIST on the GPU, TICKS deep (5), a stream in waves; answers in runs/NAME.jsonl
# SCALE: the room, 1 is about 8 GB in all (16 GB MacBook Air), 3 about 20 GB; TOGETHER: how many at once (100 for each SCALE); MAP: the map
unsetopt bgnice; cd ${0:A:h}; F=$1; T=$2; shift 2; s=${SCALE:-1}
export WAVE_METAL=${PWD:h}/field-marshal/crates/gpu/src WAVE_TELL=3 WAVE_THREADS=${THREADS:-5} WAVE_WINDOW=0 WAVE_GUESSES=0.45
: > runs/$T.taken; rm -f runs/$T.taken.gpu
/usr/bin/time -l ../field-marshal/target-gpu/release/grow3 --list /dev/null --ticks /dev/null --positions ${MAP:-columns-21}=$F --maxdist 99 --max ${TICKS:-5} --wave ${TOGETHER:-$((100*s))} --one-bits 20 --threads 1 --out runs/$T.jsonl --wave-check 0 --wave-nodes $((2.2*s)) --wave-lasts $((1.2*s)) --wave-plans $((250*s)) --wave-strips $((1.6*s)) --wave-asked $((0.3*s)) --wave-cells $((60*s)) --wave-misses $((2*s)) --wave-turns 40 --wave-todo $((4*s)) --wave-from 2 --wave-most 600 --wave-tries 2 --wave-eps 0.01 --wave-stream ${STREAM:-0.6} --wave-again ${AGAIN:-1} --wave-fill 0.7 --wave-thin $((1500*s)) --wave-ahead $((300*s)) --wave-shared runs/$T.taken $@ > runs/$T.err 2>&1
echo "EXIT $?; $(grep real runs/$T.err | awk '{print $1}') s, $(grep -c '^5 ticks' runs/$T.err) solves at 5 ticks, $(grep 'peak mem' runs/$T.err | awk '{printf "%.1f GB", $1/1e9}')"
K=${F%.jsonl}.known.jsonl; [ -f $K ] && python3 compare.py runs/$T.jsonl ${TICKS:-5} $K || python3 compare.py runs/$T.jsonl ${TICKS:-5}
