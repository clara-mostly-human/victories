cd ~/Projects/victris/race/trees-build/field-marshal && cargo build --release -p victris-gpusearch --example carried 2>&1 | grep -E "^error|Finished" -A9
./target/release/examples/carried ../data/scout-nets/isolation-c220-p200-a70 pillars-21 ../../slow/q/g6381491_3e974a55.jsonl 0 262 450 > ../../slow/q/carried-262.txt 2> ../../slow/q/carried.err; echo "exit $?"
