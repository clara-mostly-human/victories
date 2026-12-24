while pgrep -f q43.sh > /dev/null; do sleep 1; done
guns=guns10 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map26.sh c-8w columns seesfor:0.35 --here 0.25 --fine 16 --walks /Users/me/Projects/victris/movement-data/onepass/columns-walks-dec23.json --out /Users/me/Projects/victris/movement-data/onepass/8/columns-8w-nobody.still
guns=guns10 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map26.sh t10-8w columns seesfor:0.35 --here 0.25 --walks /Users/me/Projects/victris/movement-data/onepass/columns-walks-dec23.json --table /Users/me/Projects/victris/movement-data/onepass/8/columns-8w-nobody.still
for c in 0,0.12 0,0.25 0,0.75 0.12,0 0.25,0 0.18,0.5 0.06,0.2; do
guns=guns10 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map24.sh h8-$c columns seesfor:0.35 --here 0.25 --share 0.35 --health --missing $c --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/8/columns-8e /Users/me/Projects/victris/movement-data/onepass/h/e-$c
done
