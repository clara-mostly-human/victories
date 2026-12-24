# three.sh NAME FORM EXTRA..
cd ~/Projects/victris/movement/field-marshal
name=$1; form=$2; shift 2
target/release/onepass columns-21 /Users/me/Projects/victris/movement-data/setups/dec23-0337/columns-5hp.pack /Users/me/Projects/victris/movement-data/still/columns-songbird-dec23.json --own /Users/me/Projects/victris/movement-data/still/columns-others-1675.json --aims /Users/me/Projects/victris/movement-data/onepass/columns-shots.u16 --three /Users/me/Projects/victris/movement-data/onepass/columns-guns4-dec23-mean.f32 --weights "weapons, now" --powers 0 --forms $form --ticks 1200 --least 0.01 --games ~/Projects/victris/split/join/corpus/sb --ready 3 "$@" > /private/tmp/claude-502/s/621602841417/scratchpad/$name.txt 2>&1
echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/$name.txt
