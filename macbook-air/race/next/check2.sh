# the core loop's sums map by map: the new loop has to pick the same lines as the old one
cd ~/Projects/victris/race/next/field-marshal
for m in arena-21 columns-21 pillars-21; do
  grep -q "^DONE core $m exit 0" ../checks.txt && continue
  s=$(date +%s); ./target/release/examples/core ../data/scout-nets/isolation-c220-p200-a90 700 4 $m > ../core-$m.txt 2>&1; echo "DONE core $m exit $? after $(( $(date +%s) - s )) s" >> ../checks.txt
done
echo ALL
