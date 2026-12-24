# ship10.sh MAP: waits for tables, pads, both and the packing, then writes the json
m=$1; X=8e; D=/Users/me/Projects/victris/movement-data/onepass/8
while [ ! -f $D/up/done-$m-$X ] || ! grep -q "EXIT 0" /private/tmp/claude-502/s/621602841417/scratchpad/$X-both-$m.txt; do sleep 2; done
python3 -I /private/tmp/claude-502/s/621602841417/scratchpad/mkjson10.py /private/tmp/claude-502/s/621602841417/scratchpad $D/up/$m-$X.json $m $X "we play our best move, they their best answer 35% of the time, else by habit; setups and weapons paid by the kind of place, counted from tick 60 on"
