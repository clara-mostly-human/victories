#!/bin/sh
# run.sh FIRST POSITIONS [AT_ONCE] : positions FIRST and on, AT_ONCE of them side by side (default: a core each, but no
# more than the memory holds at 4 GB each). About 2.2 million lines a position. A line a search in out/, so a run can be read
# or stopped at any time:  python3 wider.py out/wider-*.txt
cd "$(dirname "$0")"; mkdir -p out
C=$(getconf _NPROCESSORS_ONLN); G=$(awk '/MemAvailable/ {print int($2/4194304)}' /proc/meminfo 2>/dev/null); [ -n "$G" ] && [ "$G" -ge 1 ] && [ "$G" -lt "$C" ] && C=$G
./engine/target/release/examples/wider arena-21 arena-21.w512x256.json $1 $2 ${3:-$C} 1200000 182000 301000 1024 > out/wider-$1.txt 2>&1
python3 wider.py out/wider-$1.txt
