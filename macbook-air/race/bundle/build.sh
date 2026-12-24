cd ~/Projects/victris/race/bundle
for v in ended plain; do (cd $v/field-marshal && cargo build --release -p victris-gpusearch --example turns --example chain --example turnsL --example slowfull --example compare) > build-$v.log 2>&1; echo "$(date +%T) $v exit $?" >> built.txt; done
