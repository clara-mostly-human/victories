cd ~/Projects/victris/race/bundle
for v in ended plain; do (cd $v/field-marshal && cargo build --release -p victris-gpusearch --example compare2) > build2-$v.log 2>&1; echo "$(date +%T) compare2 $v exit $?" >> built.txt; done
