while pgrep -f nine.sh > /dev/null; do sleep 1; done
for n in 9w 9f; do w="weapons, now"; [ $n = 9f ] && w="feet, now"
 for ev in "" "--even"; do o=$n; [ -n "$ev" ] && o=${n}e
 env guns=guns11 sb=/Users/me/Projects/victris/movement-data/still/columns-songbird-dec23l.json own=/Users/me/Projects/victris/movement-data/still/columns-others-dec23l.json weights="$w" zsh /private/tmp/claude-502/s/621602841417/scratchpad/map44.sh mv-$o columns seesfor:0.35 --here 0.25 --table /Users/me/Projects/victris/movement-data/onepass/8/columns-$n-nobody.still --moves /private/tmp/claude-502/s/621602841417/scratchpad/mt/turns.jsonl /private/tmp/claude-502/s/621602841417/scratchpad/mt/$o.txt $ev
 done; done
