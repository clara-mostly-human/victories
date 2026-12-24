# packp.sh MAP: the power-up tables, 0 whole, 1 to 14 less the one before (byte by byte), zipped, in parts of at most 19 MB
cd /Users/me/Projects/victris/movement-data/onepass/e; mkdir -p up
one() { # NAME K
  if [ $2 = 0 ]; then gzip -c6 $1-0.add > up/$1-0.add.gz; f=up/$1-0.add.gz; else /private/tmp/claude-502/s/621602841417/scratchpad/delta $1-$2.add $1-$(($2-1)).add up/$1-$2.diff > /dev/null; gzip -f6 up/$1-$2.diff; f=up/$1-$2.diff.gz; fi
  if [ $(stat -f %z $f) -gt 19000000 ]; then split -b 19000000 -a 1 -d $f $f.part && rm $f; fi
}
for n in both one; do for k in $(seq 0 14); do one $1-5e-pads-$n $k & if [ $((k % 5)) = 4 ]; then wait; fi; done; wait; done
shasum -a 256 $1-5e-pads-both-?.add $1-5e-pads-both-1[0-4].add $1-5e-pads-one-?.add $1-5e-pads-one-1[0-4].add > up/$1-5e-pads.sha256
echo over > up/done-pads-$1
