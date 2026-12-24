#!/bin/bash
# once a minute during the real-clock games: which other programs use the processor
while pgrep -f 'between/b-timed[.]sh' > /dev/null; do echo "$(date +%T) $(ps -axo %cpu,comm -r | grep -v 'release/arena' | awk 'NR>1 && $1>8 {n=split($2,p,"/"); printf "%s %s; ", $1, p[n]}')"; sleep 60; done
