# pack8.sh MAP NAME: the eleven tables zipped, in parts of at most 19 MB, with the sums of the unzipped files; then the power-ups as changes in one archive
cd /Users/me/Projects/victris/movement-data/onepass/8; mkdir -p up
ls $1-$2-*.still | xargs -P 5 -I{} sh -c 'gzip -c6 {} > up/onepass-{}.gz && split -b 19m -a 1 -d up/onepass-{}.gz up/onepass-{}.gz.part && rm up/onepass-{}.gz'
shasum -a 256 $1-$2-*.still > up/$1-$2.sha256
for n in both one; do for k in $(seq 0 14); do
  ( if [ $k = 0 ]; then gzip -c6 $1-$2-pads-$n-0.add > up/$1-$2-pads-$n-0.add.gz; else /private/tmp/claude-502/s/621602841417/scratchpad/delta $1-$2-pads-$n-$k.add $1-$2-pads-$n-$((k-1)).add up/$1-$2-pads-$n-$k.diff > /dev/null; gzip -f6 up/$1-$2-pads-$n-$k.diff; fi ) &
  if [ $((k % 5)) = 4 ]; then wait; fi
done; wait; done
shasum -a 256 $1-$2-pads-both-?.add $1-$2-pads-both-1[0-4].add $1-$2-pads-one-?.add $1-$2-pads-one-1[0-4].add > up/$1-$2-pads.sha256
cd up; tar cf - $1-$2-pads-*.gz $1-$2-pads.sha256 | split -b 19900000 -a 2 -d - $1-$2-pads.tar.part
rm $1-$2-pads-*.gz $1-$2-pads.sha256
echo over > done-$1-$2
rm -f /Users/me/Projects/victris/movement-data/onepass/8/$1-$2-pads-*.add
