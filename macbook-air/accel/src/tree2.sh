cd /Users/me/Projects/victris/accel
for n in $@; do D=/Users/me/Projects/victris/race/$n; O=out/tree/$n; mkdir -p $O/up; ln -sf $D/b*.bin $O/up/; out/ends out/rows $O/up $O/up/reqs.bin $O/ends.bin ; out/ends out/rows $O/up $O/up/reqs2.bin $O/ends2.bin; done
