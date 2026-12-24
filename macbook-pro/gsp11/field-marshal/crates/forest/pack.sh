#!/bin/bash
# pack.sh TO.tgz [FILE ..]: the package for a Mac (run.sh, m1max.sh, the source, the settings of the training games on pillars). It has no networks but the small ones
# that the kernels' tests read: those of the training come by another way and are not for the repository. The scripts are read by macOS's bash 3.2.
set -e
here=$(cd "$(dirname "$0")/../.." && pwd); to=$(realpath "$1"); t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/field-marshal/models/pv" "$t/root/pillars-21"
(cd "$here" && tar cf - --exclude target --exclude '*.orig' Cargo.toml Cargo.lock README.md run.sh crates playbooks tools versions) | tar xf - -C "$t/field-marshal"
cp "$here"/models/pv/{arena,columns,pillars}-21.json "$t/field-marshal/models/pv/"
cp "$here/crates/forest/run.sh" "$here/crates/forest/m1max.sh" "$t/"
r=$t/root/pillars-21; touch "$r/reach" "$r/whole" "$r/dodge" "$r/dodge_into" "$r/by_table"
echo 6400 > "$r/lines.txt"; echo 100 > "$r/steady.txt"; echo 2 > "$r/odds.txt"; echo 1 > "$r/sum_aims.txt"; echo 0.25,1 > "$r/habit.txt"; echo 12000 > "$r/mix.txt"
# (more of the settings, such as starts.txt and the boards it names: they come from the training and are not for the repository either)
if [ $# -gt 1 ]; then cp "${@:2}" "$r/"; fi
tar czf "$to" -C "$t" .
sha256sum "$to"
