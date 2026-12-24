# follow.sh OUT REPLAY BOOK...: each playbook decides on every turn of one ladder game, tick after tick as in a match, all at the same time
cd /Users/me/Projects/victris/split/join/games
o=$1; r=$2; shift 2
export VICTRIS_STORE_BITS=${BITS:-22}
for b in $@; do ./hiddenworth8 $b.json fo/$o-$b.jsonl $r --every 1 --seen 1 --all 0 > fo/$o-$b.log 2>&1 & done
wait
date > fo/$o.done
