#!/bin/bash
# press.sh: macOS's own word on the memory every second (1 well, 2 warning, 4 critical); at each change, and once a minute, how much the groups of programs hold
cd /Users/me/Projects/victris/scratch/gsp1; o=0; n=0
while [ ! -e press.stop ]; do
  l=$(sysctl -n kern.memorystatus_vm_pressure_level)
  if [ $l != $o ] || [ $((n%60)) = 0 ]; then
    echo "$(date +%T) level $l, $(memory_pressure -Q | sed -n 's/.*free percentage: //p') free; $(vm_stat | awk '/Pages free/ {f=$3} /speculative/ {s=$3} /compressor/ {c=$5} /inactive/ {i=$3} /File-backed/ {b=$3} END {printf "free %d, inactive %d, file-backed %d, compressor %d MB",(f+s)/64,i/64,b/64,c/64}'); $(ps -axo rss,comm | awk '/ownplay/ {o+=$1; next} /node|[Pp]ython/ {b+=$1; k++; next} /Brave|Chrome/ {w+=$1; next} {a+=$1} END {printf "resident: training %d, node and python %d (%d programs), browsers %d, all else %d MB",o/1024,b/1024,k,w/1024,a/1024}')"
  fi
  o=$l; n=$((n+1)); sleep 1
done
