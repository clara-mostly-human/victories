# tree.sh NAME: the plans of a dump's last ticks, by the GPU, into out/tree/NAME
cd /Users/me/Projects/victris/accel
for n in $@; do D=/Users/me/Projects/victris/race/$n; O=out/tree/$n; mkdir -p $O/in; ln -sf $D/b*.bin $O/in/; rm -f $O/in/bounds.bin; ln -sf $D/lasts_gstates.bin $O/in/states.bin; ln -sf $D/lasts_world_x.bin $O/in/world_x.bin
OUT=$O REPS=1 MACROS=PLANS=1 T=dump:$PWD/$O/in:out/take/k5 src/w5.sh | grep "from noth" ; done
