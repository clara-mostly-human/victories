#!/bin/bash
# Two and three GPU searches at once, each a process of its own, as bots that think at the same moment.
#   run.sh CRATES_FOLDER(field-marshal of the checkout) NETS_FOLDER OUT_FOLDER [MOVES A CASE, 20] [ROOM, 800000]
# Needs the branch claude/project-thread-xg7ap1 from the commit in README.txt on. About 9 minutes for 20 moves, twice
# (hand-overs one by one, then 12 written down ahead); takes the GPU and 3 to 6 cores, and up to 5 GB.
# Send back everything in OUT_FOLDER; total.py's table is in OUT_FOLDER/table.txt.
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$1"; nets=$2; out=$3; moves=${4:-20}; room=${5:-800000}
mkdir -p "$out"
[ "${SEVERAL_BUILT:-0}" = 1 ] || cargo build --release -p victris-gpusearch --example speed 2> "$out/build.txt"
speed=${SPEED:-target/release/examples/speed}
# the cases by columns: what search A, B and C do in each; "-" sits out
F=t8h128; W=2k0w2048n512$F
cases="
$W             -                 -
$W             $W                -
$W             $W                $W
2k0w1024n512$F 2k0w1024n512$F    2k0w1024n512$F
1k0w2048n512$F 1k0w2048n512$F    1k0w2048n512$F
$W             1k0w1024n512$F    -
$W             2k0w512n512$F     -
$W             1k0w512n512$F     -
$W             1k0w256n512$F     -
$W             1k0w512n512$F     1k0w512n512$F
3w1024         $W                -
3w1024         3w1024            -
$W             -                 -
"
[ -z "$SEVERAL_CASES" ] || cases=$SEVERAL_CASES
column() { echo "$cases" | awk -v c="$1" 'NF { printf "%s%s", (n++ ? "," : ""), $c }'; }
echo "$(column 1)" > "$out/ways-A.txt"; echo "$(column 2)" > "$out/ways-B.txt"; echo "$(column 3)" > "$out/ways-C.txt"
pids=
trap 'for p in $pids; do kill $p 2>/dev/null || true; done' EXIT
for armed in ${SEVERAL_ARMED:-0 12}; do
    # (a third of a minute to open the stores and play the games beforehand)
    from=$(( $(date +%s) + ${SEVERAL_LEAD:-25} ))
    { date; uptime; sysctl -n machdep.cpu.brand_string 2>/dev/null || true; } > "$out/when-$armed.txt"
    pids=
    n=1
    for s in A B C; do
        GPUSEARCH_BUSY=1 GPUSEARCH_AHEAD=$armed GPUSEARCH_FROM=$from "$speed" "$nets" 450 100 "$room" "$moves" "$(column $n)" > "$out/$s-$armed.txt" 2>&1 &
        pids="$pids $!"; n=$((n + 1))
    done
    for p in $pids; do wait $p; done
    pids=
    uptime >> "$out/when-$armed.txt"
    { echo "== hand-overs ahead: $armed"; python3 -I "$here/total.py" "$out" "$armed"; } | tee -a "$out/table.txt"
done
