while pgrep -f q23.sh > /dev/null; do sleep 1; done
for c in 0.25,0.25 0.75,0.75 0.25,0.75 0.75,0.25 0.5,0.5 0.12,0.12 0.5,0.12 0,0.75; do
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map15.sh hh-$c columns habit --here 0.25 --share habit --health --missing $c --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/6/columns-6h /Users/me/Projects/victris/movement-data/onepass/h/t-$c
done
