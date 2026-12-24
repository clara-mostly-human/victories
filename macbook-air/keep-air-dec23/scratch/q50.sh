export guns=guns10
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map47.sh hv columns seesfor:0.35 --here 0.25 --share 0.35 --health --missing 0.12,0 --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/8/columns-8e /Users/me/Projects/victris/movement-data/onepass/h/v-0.12,0
cmp /Users/me/Projects/victris/movement-data/onepass/h/v-0.12,0-one-0.add "/Users/me/Projects/victris/movement-data/onepass/h/e-0.12,0-one-0.add" && cmp /Users/me/Projects/victris/movement-data/onepass/h/v-0.12,0-both-0.add "/Users/me/Projects/victris/movement-data/onepass/h/e-0.12,0-both-0.add" && echo SAME
for m in pillars arena; do for c in 0,0.12 0,0.25 0,0.75 0.12,0 0.12,0.12 0.12,0.25 0.12,0.75 0.25,0 0.25,0.12 0.25,0.25 0.25,0.75; do
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map47.sh h9-$m-$c $m seesfor:0.35 --here 0.25 --share 0.35 --health --missing $c --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/8/$m-8e /Users/me/Projects/victris/movement-data/onepass/h/$m-$c
echo $m $c $(tail -1 /private/tmp/claude-502/s/621602841417/scratchpad/h9-$m-$c.txt) $(date +%H:%M:%S)
done; done
