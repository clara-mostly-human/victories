# TIRED 64, 256 and 1024 against the bundle without the cure: four sets of turns (new positions, batches), then the 97 turns (how far off), then the sets again and the bundle's second pass
T=$HOME/Projects/victris/race; cd $T/waiting; N=$T/trees-build/data/scout-nets/isolation-c220-p200-a70
one() { # name map replay seat ticks
o=speed/$v-$1-$r.txt; [ -s $o ] && return; SLOW_MAP=$2 $X/slowfull $N $3 $4 $5 450 f512t8 > $o.part 2> $o.err && mv $o.part $o; echo "$(date +%T) $o"; }
sets() { r=$1; for v in plain t256 t64 t1024; do X=$T/bundle/$v/field-marshal/target/release/examples
one open-game arena-21 $T/slow/s/g6382621_ea5ae700.jsonl 1 20,40,60,100,140,180,220,260,300,310
one pillars-game pillars-21 $T/slow/q/g6381491_3e974a55.jsonl 0 20,40,60,80,100,120,140,160,180,200
one columns-slow columns-21 $T/slow/pack/g6379860_7b332c1e.jsonl 0 479,484,489,491,494,495,496,501,505,508
one open-slow arena-21 $T/slow/pack/g6379464_d473c3c6.jsonl 1 93,168,169,170,171,172,175,176
done; }
all97() { TURNS_TABLE=1 $T/bundle/$1/field-marshal/target/release/examples/turns $N turns-list.txt turns/b/$2.jsonl 450 300 >> turns/b/$2-table.txt 2>> turns/err.txt || exit 1; echo "$(date +%T) 97 turns $2"; }
sets 1; for v in t256 t64 t1024; do all97 $v $v; done; echo FIRST
sets 2; all97 plain plain2; echo ALL
