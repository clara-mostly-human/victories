#!/bin/bash
# pool2.sh CHECKOUT NETS_FOLDER: the second and last speed trial of the core loop with hundreds of small trees. All threads fill one batch together now, and the GPU's
# answers carry the first four turns' shares. CHECKOUT is a checkout of main at 2d25e69 with nothing changed in it; NETS_FOLDER has pillars-21.json.
# It takes about two minutes after the build, up to 6 GB of memory, and needs the GPU to itself.
[ $# = 2 ] || { sed -n 2,4p "$0"; exit 1; }
here=$(cd "$(dirname "$0")" && pwd); nets=$(cd "$2" && pwd)
cd "$1" || exit 1
# (the first trial's program is in the way, if it was here)
git ls-files --error-unmatch field-marshal/crates/gpusearch/examples/pool.rs >/dev/null 2>&1 || rm -f field-marshal/crates/gpusearch/examples/pool.rs
git diff --quiet && git apply "$here/pool2.patch" || { echo "the patch does not fit: main at 2d25e69 is needed, unchanged"; exit 1; }
cd field-marshal && cargo build --release -p victris-gpusearch --example pool || exit 1
pool=${CARGO_TARGET_DIR:-target}/release/examples/pool
# threads, trees, groups (batches under way), lines of a tree at a time
for w in "2 512 2 8" "3 512 2 8" "4 512 2 8" "6 512 2 8" "4 512 3 8" "4 512 4 16" "6 512 4 16" "6 512 3 12"; do
    echo "== $w"
    "$pool" "$nets" pillars-21 $w || echo "ended with $?"
done
