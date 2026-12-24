# packh2.sh MAP: the eleven health files of a map as one tar in parts of 19.9 MB, and its json
M=/Users/me/Projects/victris/movement-data/onepass; S=/private/tmp/claude-502/s/621602841417/scratchpad; m=$1; rm -rf $M/8/up/he-$m; mkdir -p $M/8/up/he-$m; cd $M/h
for a in 0 0.12 0.25; do for b in 0 0.12 0.25 0.75; do [ "$a,$b" = 0,0 ] && continue
 for k in one both; do nice gzip -c6 $m-$a,$b-$k-0.add > $M/8/up/he-$m/$a,$b-$k.gz & done; done; wait; done
cd $M/8/up/he-$m; ls | wc -l; tar cf - *.gz | split -b 19900000 -a 2 -d - ../$m-8e-health.tar.part; cd ..; rm -r he-$m
python3 -I $S/packh2.py $m
cat $m-8e-health.tar.part* | tar tf - | wc -l; ls $m-8e-health.tar.part* | wc -l; du -ch $m-8e-health.tar.part* | tail -1; echo PACKED
