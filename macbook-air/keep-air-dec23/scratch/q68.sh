cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
rm -f runs/tk runs/tk.gpu; : > runs/tk; ./strun.sh grow3-wave87 runs/k1000.jsonl k87 "SIZE=100 PLANS=250 NODES=2.2 LASTS=1.2 CELLS=60 STRIPS=1.6" "--wave-stream 0.6 --wave-again 1 --wave-fill 0.7 --wave-thin 1500 --wave-ahead 300 --wave-shared runs/tk"
python3 -I $S/ws.py k87 | cut -c1-100; python3 stvs.py runs/al_k87.jsonl 5 runs/cpu_k.jsonl; date; echo ALL
