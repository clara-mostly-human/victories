# the parts of tools/check-mac.sh, each its own program, so that a ladder game that begins costs only the part under way
cd ~/Projects/victris/race/next/field-marshal; export GPUSEARCH_NETS=$HOME/Projects/victris/race/next/data/scout-nets/isolation-c220-p200-a90
for t in lib metal memory pause shots undone; do
  grep -q "^DONE $t" ../checks.txt 2>/dev/null && continue
  a="--test $t"; [ $t = lib ] && a=--lib
  s=$(date +%s); cargo test --release --locked -p victris-gpusearch $a -- --nocapture > ../check-$t.log 2>&1; x=$?
  grep -q "nothing to check on this machine" ../check-$t.log && x=NOCHIP
  echo "DONE $t exit $x after $(( $(date +%s) - s )) s: $(grep 'test result' ../check-$t.log | cut -c1-70)" >> ../checks.txt
done
grep -q "^DONE core" ../checks.txt || { ./target/release/examples/core $GPUSEARCH_NETS 700 4 > ../core-new.txt 2>&1; echo "DONE core exit $?" >> ../checks.txt; }
echo ALL
