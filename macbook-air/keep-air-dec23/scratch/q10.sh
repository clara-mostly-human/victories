for h in 0.5 0.75 1.0; do
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map6.sh h-habit-$h columns habit --here $h --out /Users/me/Projects/victris/movement-data/onepass/e/h-habit-$h.still
/private/tmp/claude-502/s/621602841417/scratchpad/tgt2/release/onepass columns-21 /Users/me/Projects/victris/movement-data/setups/dec23-0337/columns-5hp.pack /Users/me/Projects/victris/movement-data/still/columns-songbird-dec23.json --weights "weapons, now" --ready 99 --dashes /Users/me/Projects/victris/movement-data/onepass/e/h-habit-$h.still --games ~/Projects/victris/split/join/corpus/sb > /private/tmp/claude-502/s/621602841417/scratchpad/dash-h-$h.txt
done
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map6.sh h-35 columns seesfor:0.35 --judge --here 0.75 --out /Users/me/Projects/victris/movement-data/onepass/e/h-35.still
echo EXIT >> /private/tmp/claude-502/s/621602841417/scratchpad/dash-h-1.0.txt
