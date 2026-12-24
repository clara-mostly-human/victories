# lines and new positions a move on turns of real games, 3 maps, with and without the patch; goes on where it was
T=$HOME/Projects/victris/race; mkdir -p $T/waiting/speed; cd $T/waiting/speed; N=$T/trees-build/data/scout-nets/isolation-c220-p200-a70
one() { # name map replay seat ticks
o=$v-$1-$r.txt; [ -s $o ] && return; SLOW_MAP=$2 $X $N $3 $4 $5 450 f512t8 > $o.part 2> $o.err && mv $o.part $o; echo "$(date +%T) $o"; }
for r in 1 2; do for v in ended plain; do X=$T/bundle/$v/field-marshal/target/release/examples/slowfull
one columns-slow columns-21 $T/slow/pack/g6379860_7b332c1e.jsonl 0 479,484,489,491,494,495,496,501,505,508
one open-slow arena-21 $T/slow/pack/g6379464_d473c3c6.jsonl 1 93,168,169,170,171,172,175,176
one open-game arena-21 $T/slow/s/g6382621_ea5ae700.jsonl 1 20,40,60,100,140,180,220,260,300,310
one pillars-game pillars-21 $T/slow/q/g6381491_3e974a55.jsonl 0 20,40,60,80,100,120,140,160,180,200
done; done
echo ALL
