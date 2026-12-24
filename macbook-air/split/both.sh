#!/bin/zsh
# both.sh: the search with GPU and Neural Engine, every batch's times; then what each chip does alone and beside the other
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; O=$R/out/both; K=$S/ne-kit/neural-engine-beside; X=$S/at-ne/target/release/examples
W=0/1/2/2048,0/1/4/2048,1/4/4/2048,1/3/4/2048,1/2/4/2048,1/1/4/2048
for m in columns-21 arena-21; do for w in tail whole; do
  echo "== trace $m $w $(date +%T) load $(sysctl -n vm.loadavg)"; perl -e 'alarm 90; exec @ARGV' $X/trace $K/nets $K/models $m $w $W 6 $O/$m-$w.csv
done; done > $O/trace.txt 2>&1
for m in columns-21 arena-21; do for w in tail whole; do
  echo "== cap $m $w $(date +%T) load $(sysctl -n vm.loadavg)"; perl -e 'alarm 90; exec @ARGV' $X/cap $K/nets $K/models $m $w
done; done > $O/cap.txt 2>&1
echo done >> $O/cap.txt
