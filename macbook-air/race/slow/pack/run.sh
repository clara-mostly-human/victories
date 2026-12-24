T=$HOME/Projects/victris/race; X=$T/trees-build/field-marshal/target/release/examples/slow; N=$T/trees-build/data/scout-nets/isolation-c220-p200-a70; cd $T/slow
W="f512t8 f256t8 f0t8 f512t1 f0t1 f64t8 f512t8w512"
SLOW_MAP=columns-21 $X $N c/g6379860_7b332c1e.jsonl 0 479,484,489,491,494,495,496,501,505,508 250 $W > columns.txt 2> columns.err; echo "columns $?"
SLOW_MAP=arena-21 $X $N o/g6379464_d473c3c6.jsonl 1 93,168,169,170,171,172,175,176 250 $W > open.txt 2> open.err; echo "open $?"
