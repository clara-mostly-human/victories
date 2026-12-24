#!/bin/sh
cd "$(dirname "$0")"; mkdir -p out
cargo build --release -p victris-gpunet --example ways5 2>&1 | grep -v "^ *Compiling" | tail -5
for m in ${1:-arena-21 columns-21 pillars-21}; do
  ./target/release/examples/ways5 $m nets/$m.json 3 8 450 off:1024:0:0:0:0 v9:1024:1:1:1:0 last:1024:1:2:1:0 wave:1024:1:0:0.25:1 waves2:1024:1:0:0.25:2 waves4:1024:1:0:0.25:4 2>&1 | tee out/ways-$m.txt
done
