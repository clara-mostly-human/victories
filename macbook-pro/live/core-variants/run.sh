#!/bin/bash
# The core's part of the search alone, for each of the versions of flow.h that lie beside this file: v0 is today's.
#   bash run.sh CHECKOUT(a git checkout that has commit 86bffad8d) NETS_FOLDER OUT_FILE [VERSIONS]
# The versions one after the other, twice over, about 40 seconds each time. No GPU. The machine is best otherwise idle.
set -e
here=$(cd "$(dirname "$0")" && pwd); repo=$1; nets=$(cd "$2" && pwd); out=$3; versions=${4:-0 1 2 3 4}
work=$(mktemp -d)
git -C "$repo" worktree add -f --detach "$work/w" 86bffad8d > /dev/null 2>&1
trap 'git -C "$repo" worktree remove --force "$work/w" > /dev/null 2>&1; rm -rf "$work"' EXIT
cd "$work/w/field-marshal"
cp "$here/core.rs" crates/gpusearch/examples/core.rs
for v in $versions; do
    cp "$here/flow_v$v.h" crates/gpusearch/src/flow.h
    cargo build --release -p victris-gpusearch --example core 2> "$work/build.txt" || { cat "$work/build.txt"; exit 1; }
    cp target/release/examples/core "$work/core$v"
done
{ date; sysctl -n machdep.cpu.brand_string 2>/dev/null; uptime
  for again in 1 2; do for v in $versions; do echo "== v$v"; "$work/core$v" "$nets" 700; done; done; uptime; } > "$out" 2>&1
grep "==\|step$" "$out"
