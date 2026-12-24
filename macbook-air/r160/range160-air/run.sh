#!/bin/sh
# 7 ticks before a hit: what they were worth to us for certain. One process a moment.
#   sh run.sh [LIST] [JOBS] [MAX_MB] [SECONDS]      defaults: late.list 4 2500 3600
# Goes down LIST from the top and adds a line a moment to air-7.jsonl. Moments with a line are skipped, so it can be
# stopped (touch stop) and started again. A process that passes MAX_MB ends without a line and is noted in ended.log.
# JOBS x MAX_MB must stay under the free memory.
cd "$(dirname "$0")" || exit 1
LIST=${1:-late.list}; J=${2:-4}; MB=${3:-2500}; S=${4:-3600}; OUT=air-7.jsonl
if [ ! -x rangeat ]; then
    RUSTFLAGS="-C target-cpu=native" cargo build --release --manifest-path field-marshal/Cargo.toml -p marshal --bin rangeat || exit 1
    cp field-marshal/target/release/rangeat .
fi
rm -f stop; touch "$OUT"
export ENTRIES=40000000 SLABS=1
tr '\n' '\0' < "$LIST" | xargs -0 -n 1 -P "$J" sh ./one.sh "$S" "$MB" "$OUT"
echo "through: $(grep -c . "$OUT") lines, $(grep -c '"why":"done"' "$OUT") solved"
