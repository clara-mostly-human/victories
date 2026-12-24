cd ~/Projects/victris/race/trees-build/field-marshal
R=../../slow/q/g6381491_3e974a55.jsonl; N=../data/scout-nets/isolation-c220-p200-a70
./target/release/examples/instep $N pillars-21 $R 0 450 262 0 1000 100 > ../../slow/q/instep-262.txt 2>> ../../slow/q/carried.err; echo "exit $?"
./target/release/examples/instep $N pillars-21 $R 0 450 230,232,234,236,238,240,243,246,255,256,261 0 1000 > ../../slow/q/instep-more.txt 2>> ../../slow/q/carried.err; echo "exit $?"
