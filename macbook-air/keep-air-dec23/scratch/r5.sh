r3() { /private/tmp/claude-502/s/621602841417/scratchpad/tgt/release/rates3 $1-21 /Users/me/Projects/victris/movement-data/setups/dec23-0337/$1-5hp.pack /Users/me/Projects/victris/movement-data/onepass/$1-shots.u16 /Users/me/Projects/victris/movement-data/still/$1-songbird-dec23.json $2 /Users/me/Projects/victris/split/join/corpus/$3 $4 $5; }
for m in columns pillars arena; do
  case $m in columns) o=/Users/me/Projects/victris/movement-data/still/columns-others-1675.json; g=sb;; *) o=/Users/me/Projects/victris/movement-data/still/$m-others-dec23.json; g=sb-$m-21;; esac
  r3 $m $o $g /private/tmp/claude-502/s/621602841417/scratchpad/h10-$m > /private/tmp/claude-502/s/621602841417/scratchpad/r10-half-$m.txt 2>&1
  r3 $m $o $g /Users/me/Projects/victris/movement-data/onepass/$m-guns5-dec23 --all > /private/tmp/claude-502/s/621602841417/scratchpad/r10-all-$m.txt 2>&1; echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/r10-all-$m.txt
done
