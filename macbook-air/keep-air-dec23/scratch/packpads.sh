# packpads.sh MAP: the pads of MAP-8e2 as changes from tick to tick, in one archive in parts
cd /Users/me/Projects/victris/movement-data/onepass/8; X=$1-8e2-pads
for n in both one; do for k in $(seq 0 14); do
  ( if [ $k = 0 ]; then gzip -c6 $X-$n-0.add > up/$X-$n-0.add.gz; else /private/tmp/claude-502/s/621602841417/scratchpad/delta $X-$n-$k.add $X-$n-$((k-1)).add up/$X-$n-$k.diff > /dev/null; gzip -f6 up/$X-$n-$k.diff; fi ) &
  if [ $((k % 5)) = 4 ]; then wait; fi
done; wait; done
shasum -a 256 $X-both-?.add $X-both-1[0-4].add $X-one-?.add $X-one-1[0-4].add > up/$X.sha256
cd up; tar cf - $X-*.gz $X.sha256 | split -b 19900000 -a 2 -d - $X.tar.part
rm $X-*.gz $X.sha256
rm -f /Users/me/Projects/victris/movement-data/onepass/8/$X-*.add
echo over > done-$X
