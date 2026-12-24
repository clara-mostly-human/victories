r3() { /private/tmp/claude-502/s/621602841417/scratchpad/tgt2/release/rates3 columns-21 /Users/me/Projects/victris/movement-data/setups/dec23-0337/columns-5hp.pack /Users/me/Projects/victris/movement-data/onepass/columns-shots.u16 /Users/me/Projects/victris/movement-data/still/columns-songbird-dec23.json /Users/me/Projects/victris/movement-data/still/columns-others-1675.json ~/Projects/victris/split/join/corpus/sb $1 --waiting --all ${@:2}; }
r3 /Users/me/Projects/victris/movement-data/onepass/columns-guns7f-dec23 --frost /Users/me/Projects/victris/movement-data/frost/columns-frost-1.jsonl > /private/tmp/claude-502/s/621602841417/scratchpad/r7f.txt 2>&1 &
r3 /Users/me/Projects/victris/movement-data/onepass/columns-guns7w-dec23 --follow > /private/tmp/claude-502/s/621602841417/scratchpad/r7w.txt 2>&1 &
r3 /Users/me/Projects/victris/movement-data/onepass/columns-guns7b-dec23 --frost /Users/me/Projects/victris/movement-data/frost/columns-frost-1.jsonl --follow > /private/tmp/claude-502/s/621602841417/scratchpad/r7b.txt 2>&1 &
wait
while pgrep -f bin/onepass12 > /dev/null; do sleep 0.5; done
for x in 7b 7w 7f 6; do
  guns=guns$x zsh /private/tmp/claude-502/s/621602841417/scratchpad/mapg.sh g$x columns habit --here 0.25 --judge --out /Users/me/Projects/victris/movement-data/onepass/h/g$x.still
done
