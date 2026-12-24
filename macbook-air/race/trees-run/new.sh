# two runs of fa829d6: the mended example steps on two maps, then today's core loop against the new one, one core, no GPU
T=$HOME/Projects/victris/race; N=$T/trees-build/data/scout-nets/isolation-c220-p200-a70; O=$T/trees-run/steps-core-air-fa829d6.txt
cd $T/steps-src/field-marshal || exit 1
cargo build --release -p victris-gpusearch --example steps --example core || exit 1
{ echo "fa829d6 on the M5 Air, $(date '+%b %d, %H:%M:%S'), networks isolation-c220-p200-a70"
  for m in columns-21 pillars-21; do echo "== steps $m"; ./target/release/examples/steps $N $m; echo "exit $?"; done
  echo "== core 700 4"; ./target/release/examples/core $N 700 4; echo "exit $?"; } > $O 2>&1
