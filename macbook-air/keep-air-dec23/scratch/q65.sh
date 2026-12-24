cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
/usr/bin/time ./cpurun.sh columns-21 runs/six24.jsonl runs/cpu_six.jsonl 900 10 6; date
export MAP=columns-21 MOST=1500 SIZE=24 WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=2.2 LASTS=1.2 CELLS=45 PLANS=150 TURNS=60 STRIPS=1.6 WAVE_GUESSES=0.45
./alike.sh grow3-wave84 6 runs/six24.jsonl six84 --wave-stream 0.3 --wave-again 6 --wave-fill 0.9; date; echo ALL
