#!/bin/sh
# What the last K ticks before a hit were worth (storeaudit --range), one moment at a time.
#   sh range.sh REPO K PART OF THREADS [SECONDS]
# REPO: a clone of clara-mostly-human/victories. PART of OF: which share of the 160 moments (1 2 = first of two).
# Reads the files beside this script; works and writes in ./range-work: k$K-$PART-of-$OF.jsonl, a line a moment.
set -e
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd); K=$2; PART=$3; OF=$4; T=$5; S=${6:-600}
mkdir -p range-work/games; cd range-work; W=$PWD
git -C "$REPO" fetch -q origin claude/project-thread-xrd2ll
[ -d src ] || { git -C "$REPO" worktree add -f --detach "$W/src" e6b2ca5 >/dev/null; git -C src apply "$HERE/rangeat.patch"; }
[ "$(uname)" = Linux ] && { cd src; git apply "$HERE/linux-stub.patch" 2>/dev/null || true; cd ..; }
[ -x rangeat ] || { cargo build --release --manifest-path src/field-marshal/Cargo.toml -p marshal --bin rangeat; cp src/field-marshal/target/release/rangeat .; }
tar xzf "$HERE/replays-18.tgz" -C games
# every OF-th moment, fastest first, so each share has the same mix
awk -v p="$PART" -v n="$OF" -v g="$W/games/r-d3/" 'NR % n == p % n { print g $0 }' "$HERE/all-names.mom" > "part-$PART-of-$OF.mom"
./rangeat --moments "part-$PART-of-$OF.mom" --k "$K" --budget "$S" --threads "$T" > "k$K-$PART-of-$OF.jsonl"
