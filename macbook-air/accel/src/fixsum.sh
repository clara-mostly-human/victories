#!/bin/zsh
# fixsum.sh PREFIX...: games won, lost and drawn by A over all the pairs so far, and what its decisions ran on
cd /Users/me/Projects/victris/accel
for p in $*; do cat out/fx-$p*.txt | awk -v p=$p '/^A [0-9]+ - B/ {a+=$2; b+=$5; d+=$8; g+=$10}
 /^A (pv|\(pond)/ {n=$2; sub(":","",n); c[n]+=$3} /no answer/ {q++} /REJECTED/ {r[$1]+=$4}
 END {if(g){s=(a+d/2)/g; v=(a*(1-s)^2+b*s^2+d*(0.5-s)^2)/g; printf "%s: %d games, A won %d lost %d drew %d: %.1f%% +- %.1f; no answer in time %d;", p,g,a,b,d,100*s,196*sqrt(v/g),q; for(k in c) printf " %s %d", k,c[k]; print ""} else print p ": no pair done"}'; done
