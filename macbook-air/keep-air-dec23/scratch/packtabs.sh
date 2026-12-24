cd /Users/me/Projects/victris/movement-data/onepass/8
ls $1-8e-*.still | xargs -P 5 -I{} sh -c 'gzip -c6 {} > up/onepass-{}.gz && split -b 19m -a 1 -d up/onepass-{}.gz up/onepass-{}.gz.part && rm up/onepass-{}.gz'
shasum -a 256 $1-8e-*.still > up/$1-8e.sha256
echo over > done-tabs-$1
