cd ~/Projects/victris/race/trees-build/field-marshal
N=../data/scout-nets/isolation-c220-p200-a70; O=../../slow/q
./target/release/examples/instep $N $1 ../../slow/$2 $3 450 $4 0 > $O/$5 2>> $O/carried.err; echo "exit $?"
