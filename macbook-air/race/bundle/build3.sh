cd ~/Projects/victris/race/bundle
for v in t256 t64 t1024; do (cd $v/field-marshal && cargo build --release -p victris-gpusearch --example slowfull --example turns --example compare2 --example chain) > build-$v.log 2>&1; echo "$(date +%T) $v exit $?" >> built.txt; done
