cd ~/Projects/victris/movement/field-marshal; M=~/Projects/victris/movement-data
G=${GAMES:-lad2}; R=${RATES:-$M/onepass/rates-157.json}
one() { echo "== $*"; ${BIN:-target/release/onepass} columns-21 $M/setups/columns-5hp.pack $M/still/columns-songbird-dec23.json --aims $M/onepass/columns-shots.u16 --powers 0 --ticks 900 --least 0.02 --games ~/Projects/victris/split/join/corpus/$G --ready ${READY:-3} --judge "$@" | grep "they answer\|judge\|really better\|    we get\|    they get\|what then\|_* take: \|can get:"; }
[ -f $S/forms.sh ] && . $S/forms.sh
echo over
