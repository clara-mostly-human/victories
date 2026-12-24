S=/private/tmp/claude-502/s/621602841417/scratchpad; cd /Users/me/Projects/victris/race
until grep -q "^arena 0.25,0.75 EXIT" $S/q50.log; do sleep 3; done
export MAP=columns-21 MOST=600 SIZE=12 WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=1.1 LASTS=0.7 CELLS=30 PLANS=150 TURNS=40 STRIPS=1.0 WAVE_GUESSES=0.45
for b in 79 82; do ./alike.sh grow3-wave$b 5 runs/hard48.jsonl hx$b --wave-stream 0.3 --wave-again 12 > runs/al_hx$b.txt 2>&1; echo "== wave$b: $(grep real runs/al_hx$b.err | awk '{print $1}') s"; tail -3 runs/al_hx$b.txt | cut -c1-300; python3 stvs.py runs/al_hx$b.jsonl 5 runs/check5_cpu_b.jsonl; date; done
