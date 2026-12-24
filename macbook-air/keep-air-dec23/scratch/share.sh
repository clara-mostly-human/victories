for x in 0.7 1.0; do n=8x${x/./}
 env guns=guns11 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map44.sh c-$n columns seesfor:$x --here 0.25 --fine 16 --out /Users/me/Projects/victris/movement-data/onepass/8/columns-$n-nobody.still
 env guns=guns11 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map44.sh mv-$n columns seesfor:$x --here 0.25 --table /Users/me/Projects/victris/movement-data/onepass/8/columns-$n-nobody.still --moves /private/tmp/claude-502/s/621602841417/scratchpad/mt/turns.jsonl /private/tmp/claude-502/s/621602841417/scratchpad/mt/$n.txt
done
