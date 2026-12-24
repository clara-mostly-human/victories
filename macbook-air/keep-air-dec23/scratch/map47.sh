# map.sh NAME MAP FORM EXTRA..
cd ~/Projects/victris/movement/field-marshal
name=$1; m=$2; form=$3; shift 3
case $m in columns) g=sb; ot=/Users/me/Projects/victris/movement-data/still/columns-others-1675.json;; *) g=sb-$m-21; ot=/Users/me/Projects/victris/movement-data/still/$m-others-dec23.json;; esac
/private/tmp/claude-502/s/621602841417/scratchpad/bin/onepass46 $m-21 /Users/me/Projects/victris/movement-data/setups/${pk:-dec23-0337}/$m-5hp.pack ${sb:-/Users/me/Projects/victris/movement-data/still/$m-songbird-dec23.json} --own ${own:-$ot} --aims /Users/me/Projects/victris/movement-data/onepass/$m-shots.u16 --three /Users/me/Projects/victris/movement-data/onepass/$m-$guns-dec23-mean.f32 --waiting /Users/me/Projects/victris/movement-data/onepass/$m-$guns-dec23-waiting.f32 --paid /Users/me/Projects/victris/movement-data/onepass/$m-$guns-dec23.json --weights "${weights:-weapons, now}" --powers 0 --forms $form --ticks 1200 --least 0.01 --games ${games:-/Users/me/Projects/victris/split/join/corpus/$g} --ready 3 "$@" > /private/tmp/claude-502/s/621602841417/scratchpad/$name.txt 2>&1
echo EXIT $? >> /private/tmp/claude-502/s/621602841417/scratchpad/$name.txt
