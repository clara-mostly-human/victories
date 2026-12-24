cd /Users/me/Projects/victris/movement-data/onepass/c; mkdir -p up
ls columns-5c-*.still | xargs -P 6 -I{} sh -c 'gzip -c6 {} > up/onepass-{}.gz && split -b 19m -a 1 -d up/onepass-{}.gz up/onepass-{}.gz.part && rm up/onepass-{}.gz'
echo over > up/done
