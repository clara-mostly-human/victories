# where the GPU's time goes: steps on two maps, then speed with the share of the time the GPU is at work
T=$HOME/Projects/victris/race; N=$T/trees-build/data/scout-nets/isolation-c220-p200-a70
cd $T/trees-build/field-marshal || exit 1
cargo build --release -p victris-gpusearch --example steps --example speed || exit 1
{ for m in columns-21 pillars-21; do ./target/release/examples/steps $N $m; done
  GPUSEARCH_BUSY=1 ./target/release/examples/speed $N 450 100 1000000 12 2k0w2048t8h128,2k1w2048t8h128,2k0w2048; } > $T/trees-run/groups-steps-air.txt 2>&1
