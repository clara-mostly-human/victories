#!/bin/zsh
# alone.sh BIN FILE TAG "ENV" "ARGS": one position (or a few) by itself at 5 ticks, counted (WAVE_COUNT); what runs on the GPU for a list waits meanwhile
cd /Users/me/Projects/victris/race; P=($(pgrep -f "runs/sp_out[0-9]*.in" | xargs -I{} sh -c 'ps -o pid=,comm= -p {}' | grep bin/fed | awk '{print $1}')); [ -n "$P" ] && kill -STOP $P
export MAP=${MAP:-columns-21} MOST=${MOST:-1500} SIZE=${SIZE:-1} WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=${NODES:-0.6} LASTS=${LASTS:-0.5} CELLS=16 PLANS=60 TURNS=20 STRIPS=0.6 WAVE_GUESSES=0.45; [ -z "$PLAIN" ] && export WAVE_COUNT=1
env ${=4} ./alike.sh $1 ${D:-5} $2 $3 ${=5} > runs/al_$3.txt 2>&1
[ -n "$P" ] && kill -CONT $P
grep "^${D:-5} ticks: Went" runs/al_$3.err | tail -1 | sed -E 's/.*waves: ([0-9]+), gpu_ms: ([0-9]+).*nodes: \[([^]]*)\].*worked: \[([^]]*)\].*nodes: ([0-9]+), lasts: ([0-9]+), strips: ([0-9]+).*steps: ([0-9]+), games: ([0-9]+).*/\1 waves \2 ms; by ticks \3; worked on \4; \5 positions, \6 last ticks, \7 strips, \8 steps, \9 games/'; grep "needed, by" runs/al_$3.err | tail -1; tail -1 runs/al_$3.jsonl
grep "^5 ticks: Went" runs/al_$3.err | sed -E 's/.*waves: ([0-9]+), gpu_ms: ([0-9]+).*nodes: ([0-9]+), lasts: ([0-9]+), strips: ([0-9]+).*steps: ([0-9]+).*carried: (\([0-9, ]+\)), left: ([0-9]+), carry_ms.*short: ([A-Za-z]+)(.*)when: (.*)/\1 waves \2 ms, \3 pos \4 lasts \5 strips \6 steps, carried \7 left \8, \9 /'; [ -n "$PLAIN" ] && python3 gcount.py runs/al_$3.err runs/al_$3.jsonl 5
