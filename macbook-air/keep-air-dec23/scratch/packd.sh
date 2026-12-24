# packd.sh MAP: zipped parts of at most 19 MB, and the sums of the unzipped files
cd /Users/me/Projects/victris/movement-data/onepass/e; mkdir -p up
ls $1-5e-*.still | xargs -P 5 -I{} sh -c 'gzip -c6 {} > up/onepass-{}.gz && split -b 19m -a 1 -d up/onepass-{}.gz up/onepass-{}.gz.part && rm up/onepass-{}.gz'
shasum -a 256 $1-5e-*.still > up/$1-5e-dec23.sha256
echo over > up/done-$1
