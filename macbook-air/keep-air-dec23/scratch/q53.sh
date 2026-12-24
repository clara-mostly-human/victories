S=/private/tmp/claude-502/s/621602841417/scratchpad; M=/Users/me/Projects/victris/movement-data/onepass; export guns=guns11
for m in pillars arena; do
zsh $S/map49.sh zv1-$m $m seesfor:0.35 --here 0.25 --zone 380 --pushes 0.21,0.21,0.29,0.39 --late 380 --near 8 --best 25 --real --settled $M/8/$m-8e-nobody.still
k=$(grep "^25 ticks" $S/zv1-$m.txt | sed 's/.*; //')
zsh $S/map49.sh zv2-$m $m seesfor:0.35 --here 0.25 --zone 380 --pushes 0.21,0.21,0.29,0.39 --late 380 --near 8 --steps 8 --keep $k --check 545,497,440,384 --out $M/late/$m-end
rm -f $M/late/$m-end-380.still; cd $M/late; nice gzip -c6 $m-end.u16 | split -b 19922944 -a 2 -d - $m-end-8e.u16.gz.part; echo "$m done $k $(date +%H:%M:%S)"
done
