cd ~/Projects/victris/movement/field-marshal
for m in pillars arena; do
 target/release/habits /Users/me/Projects/victris/split/join/corpus/sb-$m-21 /Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json --map $m-21 --of songbird --every 5 --games 2000 --from /Users/me/Projects/victris/movement-data/still/columns-songbird-dec23.json > /private/tmp/claude-502/s/621602841417/scratchpad/fit-$m-sb.txt 2>&1; echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/fit-$m-sb.txt
 target/release/habits /Users/me/Projects/victris/split/join/corpus/sb-$m-21 /Users/me/Projects/victris/movement-data/still/$m-others-dec23.json --map $m-21 --of songbird --against --every 5 --games 2000 --from /Users/me/Projects/victris/movement-data/still/columns-others-1675.json > /private/tmp/claude-502/s/621602841417/scratchpad/fit-$m-ot.txt 2>&1; echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/fit-$m-ot.txt
done
