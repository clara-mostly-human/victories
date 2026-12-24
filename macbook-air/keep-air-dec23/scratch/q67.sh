cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
rm -rf runs/both_k; GPUBIN=grow3-wave86 python3 $S/both2.py columns-21 runs/k1000.jsonl runs/both_k 10 "SIZE=100" "--wave-stream 0.6 --wave-again 1 --wave-fill 0.7 --wave-thin 1500 --wave-ahead 300"
python3 $S/ws.py bo_both_k | cut -c1-90; date
/usr/bin/time ./cpurun.sh columns-21 runs/k1000.jsonl runs/cpu_k.jsonl 600 10; date; python3 stvs.py runs/both_k/all.jsonl 5 runs/cpu_k.jsonl; echo ALL
