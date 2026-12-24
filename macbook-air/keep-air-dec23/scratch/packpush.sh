# packpush.sh MAP: the push changes of MAP, wait 0 whole, the others as the change from the wait before, in one archive in parts
S=/private/tmp/claude-502/s/621602841417/scratchpad; M=/Users/me/Projects/victris/movement-data/onepass; m=$1; U=$M/8/up/push-$m; mkdir -p $U; cd $M/hot
for s in ours theirs; do for k in $(seq 0 11); do f=$m-push-$s-$k
 ( if [ $k = 0 ]; then nice gzip -c6 $f.add > $U/$f.add.gz; else $S/delta $f.add $m-push-$s-$((k-1)).add $U/$f.diff >/dev/null; nice gzip -f6 $U/$f.diff; fi ) &
 [ $((k % 6)) = 5 ] && wait; done; done; wait
shasum -a 256 $m-push-*.add > $U/$m-8e-push.sha256
cd $U; tar cf - * | split -b 19900000 -a 2 -d - ../$m-8e-push.tar.part; cd ..; rm -r $U; ls -la $m-8e-push.tar.part* | wc -l; echo over
