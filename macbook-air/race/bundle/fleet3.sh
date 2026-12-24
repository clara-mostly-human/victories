# fleet speed on the open map alone: v37, the same with fused steps, v36, twice; goes on where it was
cd ~/Projects/victris/race/next; export TMPDIR=$PWD/tmp FLEET_MAP=0; O=../waiting/speed/fleet.txt; touch $O
for r in 1 2; do for v in new fused old; do grep -q "^$v $r " $O && continue
l=$(../fused/field-marshal/target/release/fleet speed rel/$v 2>&1 | grep "new lines a move") && echo "$v $r $(date +%T) $l" >> $O; done; done
cat $O; echo ALL
