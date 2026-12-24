guns=guns8 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map16.sh g8-6h-columns columns habit --here 0.25 --fine 16 --out /Users/me/Projects/victris/movement-data/onepass/8/columns-8h-nobody.still
for x in 8/columns-8e 6/columns-6e 8/columns-8h 6/columns-6h; do
guns=guns8 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map16.sh t8-${x#*/} columns habit --here 0.25 --table /Users/me/Projects/victris/movement-data/onepass/$x-nobody.still &
done
wait
