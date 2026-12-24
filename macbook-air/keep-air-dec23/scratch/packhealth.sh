M=/Users/me/Projects/victris/movement-data/onepass; mkdir -p $M/8/up/he; cd $M/h
for a in 0 0.12 0.25; do for b in 0 0.12 0.25 0.75; do [ "$a,$b" = 0,0 ] && continue
 for k in one both; do nice gzip -c6 e-$a,$b-$k-0.add > $M/8/up/he/$a,$b-$k.gz & done; done; wait; done
cd $M/8/up/he; tar cf - *.gz | split -b 19900000 -a 2 -d - ../columns-8e-health.tar.part; cd ..; rm -r he; ls -la columns-8e-health.tar.part* | wc -l; echo over
