#!/bin/bash
# live-patch-check.sh in two halves, the same commands: `parts.sh checks` (parts 1 to 3) and `parts.sh games PAIRS` (part 4)
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
NETS=$S/live/nets; BOOK=$S/live/spy-master.v9c.json; OUT=$S/live/live-patch-check-output.txt; DIR=$S/live/books; mkdir -p $DIR
say() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; }
run() { say "$*"; "$@" >> "$OUT" 2>&1; echo "exit $?" | tee -a "$OUT"; }
cd $S/live/src/field-marshal || exit 1
if [ "$1" = checks ]; then
  : > "$OUT"
  { echo "c979d7607, unpacked from git"; sysctl -n machdep.cpu.brand_string; uptime; } >> "$OUT" 2>&1
  run cargo build --release -p victris-gpusearch -p marshal --examples --bins
  run cargo test --release -p victris-gpusearch --test metal -- --nocapture
  run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test metal -- --nocapture
  run cargo test --release -p victris-gpusearch --test flow --test kernels
  while pgrep -f 'target-272c/release/grow3 --list' > /dev/null; do sleep 1; done
  say "nothing else running from here"
  run cargo run --release -p victris-gpusearch --example speed -- "$NETS" 450 100 1000000 30
  run cargo test --release -p marshal --test pvflow -- --nocapture
  say "checks ended"
else
  python3 -I - "$BOOK" "$NETS" "$DIR" <<'PY'
import json, sys
book, nets, out = sys.argv[1:]
b = json.load(open(book))
# the arena reads the settings at the top of the file; the live bot's are under "default"
b = {**b.get("default", b)}
b["tree_pv_gpu_dir"] = nets
b["tree_pv_dir"] = "/Users/me/Projects/victris/scratch/live/src/field-marshal/models/pv"
for name, more in (("live", {}), ("flow", {"tree_pv_flow": True, "tree_pv_flight": 1024})):
    json.dump({**b, **more}, open(f"{out}/{name}.json", "w"))
PY
  for k in $(seq 1 $2); do run env ARENA_THINK=1 target/release/arena --pairs 1 --seed $k --threads 1 --a "$DIR/flow.json" --b "$DIR/live.json"; done
  say "games ended"
fi
