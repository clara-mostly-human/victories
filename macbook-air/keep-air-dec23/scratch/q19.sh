r3() { m=$1; case $m in columns) g=sb; ot=/Users/me/Projects/victris/movement-data/still/columns-others-1675.json;; *) g=sb-$m-21; ot=/Users/me/Projects/victris/movement-data/still/$m-others-dec23.json;; esac
 /private/tmp/claude-502/s/621602841417/scratchpad/bin/rates3-3 $m-21 /Users/me/Projects/victris/movement-data/setups/dec23-0337/$m-5hp.pack /Users/me/Projects/victris/movement-data/onepass/$m-shots.u16 /Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json $ot ~/Projects/victris/split/join/corpus/$g /Users/me/Projects/victris/movement-data/onepass/$m-guns7c-dec23 --waiting --all --follow --nets > /private/tmp/claude-502/s/621602841417/scratchpad/r7c-$m.txt 2>&1; }
r3 columns & r3 arena & r3 pillars & wait
guns=guns6 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map13.sh roll-arena arena habit --here 0.25 --roll 12
guns=guns7c zsh /private/tmp/claude-502/s/621602841417/scratchpad/map13.sh roll7c-columns columns habit --here 0.25 --roll 12
guns=guns7c zsh /private/tmp/claude-502/s/621602841417/scratchpad/map13.sh roll7c-arena arena habit --here 0.25 --roll 12
