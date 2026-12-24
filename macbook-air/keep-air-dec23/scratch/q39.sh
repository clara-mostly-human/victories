while pgrep -f q38.sh > /dev/null; do sleep 1; done
zsh /private/tmp/claude-502/s/621602841417/scratchpad/pack10.sh columns 8e > /private/tmp/claude-502/s/621602841417/scratchpad/pack10-columns.log 2>&1 &
for c in 0.25,0.25 0.75,0.75 0.25,0.75 0.75,0.25 0.12,0.12 0.12,0.25 0.25,0.12 0.12,0.75 0.75,0.12; do
guns=guns10 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map20.sh h8-$c columns seesfor:0.35 --here 0.25 --share 0.35 --health --missing $c --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/8/columns-8e /Users/me/Projects/victris/movement-data/onepass/h/e-$c
done
for m in pillars arena; do
zsh /private/tmp/claude-502/s/621602841417/scratchpad/full10.sh $m 8e seesfor:0.35 0.35
zsh /private/tmp/claude-502/s/621602841417/scratchpad/pack10.sh $m 8e > /private/tmp/claude-502/s/621602841417/scratchpad/pack10-$m.log 2>&1 &
done
wait
