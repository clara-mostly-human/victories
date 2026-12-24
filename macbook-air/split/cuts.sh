#!/bin/zsh
# cuts.sh PROGRAM NETS MAP [CUT ..]: a line a way of cutting the network's work: microseconds of layers 1, 2, 3 and all three, by positions
# a CUT that starts with "alone" has the release's first layer, each view by itself
P=$1; N=$2; M=$3; shift 3
echo "$M"
for c in "$@"; do
  if [[ $c == alone* ]]; then k=${${c#alone}#,}; l=$(GPUSEARCH_ALONE_FIRST=1 CUT_ONLY=1 GPUSEARCH_CUT=$k $P $N $M 2>/dev/null | tail -1); else l=$(CUT_ONLY=1 GPUSEARCH_CUT=$c $P $N $M 2>/dev/null | tail -1); fi
  printf '%-36s%s\n' "$c" "${l#*|}"
done
