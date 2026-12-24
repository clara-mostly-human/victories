# the CPU alone over the 200, 8 threads: what each costs it
cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
/usr/bin/time ./cpurun.sh columns-21 runs/easy100.jsonl runs/cpu_easy.jsonl 300 8; date; echo ALL
