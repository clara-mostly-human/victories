#!/bin/sh
# One line, from anywhere, on a Mac or in the cloud:
#   sh /path/to/solver-check/run.sh REPO SOLVER GAMES SLICE [MINUTES] [THREADS]
# REPO     a clone of clara-mostly-human/victories (it is only fetched into; the work is in its own folder)
# SOLVER   the commit to check, e.g. d3c47f490
# GAMES    a folder with columns-games.tar, pillars-games.tar, arena-games.tar (solver-race/fill)
# SLICE    a number, another one on each machine: cloud 1, Air 2, mini 3. No two slices share a draw.
# Works in ./solver-check-SOLVER-SLICE. Every fault is a line starting DIFF, KEY, FOLD WRONG or SLAB WRONG in its
# *.txt; summary.txt (rewritten after every round, about 8 minutes) has the counts by map and depth.
set -e
REPO=$(cd "$1" && pwd); SOLVER=$2; GAMES=$(cd "$3" && pwd); SLICE=$4; MIN=${5:-10}
THREADS=${6:-$(getconf _NPROCESSORS_ONLN)}
OUT=$PWD/solver-check-$SOLVER-$SLICE
mkdir -p "$OUT/games"
git -C "$REPO" fetch -q origin claude/project-thread-1fdmet claude/project-thread-zyoe7q
[ -d "$OUT/src" ] || git -C "$REPO" worktree add -f --detach "$OUT/src" "$SOLVER" >/dev/null
cd "$OUT/src"
git fetch -q origin claude/project-thread-1fdmet
git checkout -q FETCH_HEAD -- field-marshal/crates/bot/src/bin/audit field-marshal/tools/audit
if [ "$(uname)" = Linux ]; then
    # crates/fleet only builds on a Mac: a stand-in for the one call Linux does not have
    python3 - <<'P'
p = 'field-marshal/crates/fleet/src/machine.rs'
s = open(p).read()
if 'cfg(not(target_os = "macos"))]\nfn sysctl_raw' not in s:
    s = s.replace('fn sysctl_raw(', '#[cfg(not(target_os = "macos"))]\nfn sysctl_raw(_: &str, _: *mut libc::c_void, _: usize) -> bool {\n    false\n}\n\n#[cfg(target_os = "macos")]\nfn sysctl_raw(', 1)
    open(p, 'w').write(s)
P
fi
sh field-marshal/tools/audit/build.sh 2>&1 | tail -1
cp field-marshal/target/release/audit "$OUT/audit"
cd "$OUT"
for m in columns pillars arena; do
    [ -d "games/$m" ] || { mkdir -p "games/$m"; tar xf "$GAMES/$m-games.tar" -C "games/$m"; find "games/$m" -name '*.gz' -exec gunzip -f {} +; }
    find "$OUT/games/$m" -name '*.jsonl' | sort > "$m.list"
done
cat columns.list pillars.list arena.list > all.list
# the counts of every file so far, added up
sums() {
    for w in worth raw proof kids keys; do
        echo "== $w"
        cat $w-*.txt 2>/dev/null | grep -E '^   [a-z]*-21 r[0-9]' | awk -F': ' '{n[$1": "$2]+=$3} END {for (k in n) print "   " k": " n[k]}' | sort
    done
    echo "== faults"
    cat worth-*.txt raw-*.txt proof-*.txt kids-*.txt keys-*.txt 2>/dev/null | grep -E '^(DIFF|KEY|FOLD WRONG|SLAB WRONG)' | cut -c1-160
    cat worth-*.txt | grep 'played:' || true
}
# rounds until the time is up, each with its own draw of positions
end=$(( $(date +%s) + MIN * 60 )); k=0; n=0
while [ "$(date +%s)" -lt "$end" ]; do
    seed=$(( SLICE * 100000 + k ))
    run() { mode=$1; r=$2; n=$((n + 1)); shift 2; ./audit "$mode" --list all.list --r "$r" "$@" --seed $seed --threads "$THREADS" > "$mode-$r-$n.txt" 2>&1; }
    run worth 1 --secs 15 --each 4 --wild 0.3 --folds 1
    run worth 2 --secs 60 --each 4 --wild 0.3 --folds 1
    run worth 3 --secs 70 --each 2 --wild 0.3 --slabs 1 --cap 20000
    # (--folds 1 compares fingerprints past 2 ticks, which differ for pairs of one worth: kids compares worths)
    run kids 3 --secs 30 --wild 0.3
    run kids 4 --secs 30 --by-solver 1
    # 4 ticks: the solver's answer against every turn of the checker's lists (3 ticks checked above)
    run proof 4 --secs 90 --budget 6
    r5=5; [ $((k % 2)) = 0 ] && r5=4
    run proof $r5 --secs 40 --budget 6 --frosty 1 --maxdist 4 --seed $((seed + 50000))
    # frost about to go off with its victim close by, half of the rounds with shots in the air too
    hot=blast; [ $((k % 2)) = 0 ] && hot=blast+shots
    run worth 2 --secs 20 --pick $hot --seed $((seed + 60000))
    run proof 4 --secs 30 --budget 6 --pick $hot --seed $((seed + 60000))
    run raw 1 --secs 20
    run raw 2 --secs 40
    run keys 2 --secs 40 --wild 0.3
    k=$((k + 1))
    sums > summary.txt
    echo "round $k: $(grep -cE '^(DIFF|KEY|FOLD WRONG|SLAB WRONG)' summary.txt) faults so far"
done
cat summary.txt
