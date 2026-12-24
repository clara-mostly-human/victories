S=/private/tmp/claude-502/s/621602841417/scratchpad
for m in pillars arena; do until grep -q "^$m 0.25,0.75 EXIT" $S/q50.log; do sleep 5; done; zsh $S/packh2.sh $m; done
