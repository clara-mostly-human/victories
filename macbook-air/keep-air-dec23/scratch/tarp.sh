# tarp.sh MAP: the power-up tables in one archive, in parts of 19.9 MB
cd /Users/me/Projects/victris/movement-data/onepass/e/up
for f in $(ls | grep "^$1-5e-pads.*part0$"); do b=${f%.part0}; cat $b.part* > $b && rm $b.part*; done
tar cf - $(ls | grep "^$1-5e-pads" | grep -v "tar\|done") | split -b 19900000 -a 2 -d - $1-5e-pads.tar.part
ls | grep "^$1-5e-pads" | grep -v "tar.part\|json" | xargs rm
