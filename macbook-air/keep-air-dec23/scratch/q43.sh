for c in 0.25,0.25 0.75,0.75 0.25,0.75 0.75,0.25 0.12,0.12 0.12,0.25 0.25,0.12 0.12,0.75 0.75,0.12; do
guns=guns10 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map24.sh h8-$c columns seesfor:0.35 --here 0.25 --share 0.35 --health --missing $c --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/8/columns-8e /Users/me/Projects/victris/movement-data/onepass/h/e-$c
done
zsh /private/tmp/claude-502/s/621602841417/scratchpad/arena23.sh
zsh /private/tmp/claude-502/s/621602841417/scratchpad/packtabs.sh arena > /private/tmp/claude-502/s/621602841417/scratchpad/packtabs-arena.log 2>&1 &
zsh /private/tmp/claude-502/s/621602841417/scratchpad/packpads.sh arena > /private/tmp/claude-502/s/621602841417/scratchpad/packpads-arena.log 2>&1 &
wait
