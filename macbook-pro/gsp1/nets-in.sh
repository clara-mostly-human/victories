#!/bin/bash
# nets-in.sh PACKAGE..: how many of a package's games were played with each network; also written to nets-in.log
for p in "$@"; do echo "$(basename $p): $(tar xJOf $p --include '*.txt' --exclude 'leak.txt' | grep -o ' net [0-9]*' | sort | uniq -c | awk '{printf "n%04d %d, ",$3,$1}')"; done | tee -a /Users/me/Projects/victris/scratch/gsp1/nets-in.log
