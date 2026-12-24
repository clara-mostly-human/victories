cd ~/Projects/victris/movement/field-marshal
for m in pillars arena; do
 P=/Users/me/Projects/victris/movement-data/setups/dec23-0337/$m-5hp.pack
 target/release/aims $m-21 $P /Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json /Users/me/Projects/victris/movement-data/onepass/$m-shots.u16 > /private/tmp/claude-502/s/621602841417/scratchpad/aims-$m.txt 2>&1
 target/release/rates3 $m-21 $P /Users/me/Projects/victris/movement-data/onepass/$m-shots.u16 /Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json /Users/me/Projects/victris/movement-data/still/$m-others-dec23.json /Users/me/Projects/victris/split/join/corpus/sb-$m-21 /private/tmp/claude-502/s/621602841417/scratchpad/half-$m > /private/tmp/claude-502/s/621602841417/scratchpad/r-half-$m.txt 2>&1
 target/release/rates3 $m-21 $P /Users/me/Projects/victris/movement-data/onepass/$m-shots.u16 /Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json /Users/me/Projects/victris/movement-data/still/$m-others-dec23.json /Users/me/Projects/victris/split/join/corpus/sb-$m-21 /Users/me/Projects/victris/movement-data/onepass/$m-guns4-dec23 --all > /private/tmp/claude-502/s/621602841417/scratchpad/r-all-$m.txt 2>&1; echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/r-all-$m.txt
done
