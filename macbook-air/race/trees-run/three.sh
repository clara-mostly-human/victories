# 1 against 3 trees at equal time: as many lines as each made warm in 450 ms (Dec 23, 6:43 PM), on the 48 positions of equal/, whose
# searches of 1,600,000 lines are there; and a reference of 3 trees. Every way in a program of its own: never two searches open at once.
T=$HOME/Projects/victris/race; cd $T/trees-run/three; export COMPARE_MODELS=$T/trees-kit/models COMPARE_STEP=5
X=$T/trees-build/field-marshal/target/release/examples/compare
one() { # map part count way
  o=$1-$2-$4.txt; [ -s $o ] && [ $(grep -c ^SAID $o) = $3 ] && return
  $X look $T/trees-kit/nets $1 $T/trees-kit/games-$1.txt $2 $3 $4 > $o 2> $o.err & p=$!
  most=0; while kill -0 $p 2>/dev/null; do r=$(ps -o rss= -p $p | tr -d ' '); [ "${r:-0}" -gt $most ] && most=$r; sleep 0.5; done
  echo "$(date +%H:%M:%S) $1 $2 $4: $(grep -c ^SAID $o) of $3, at most $((most/1024)) MB"
}
for part in ${PARTS:-26 32 38 44}; do
  one columns-21 $part 6 g746501f512t8; one columns-21 $part 6 g1060557k3w1024f512t8; one columns-21 $part 6 g1600000k3w1024f512t8
  one pillars-21 $part 6 g850628f512t8; one pillars-21 $part 6 g1194646k3w1024f512t8; one pillars-21 $part 6 g1600000k3w1024f512t8
done
