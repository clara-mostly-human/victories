#!/bin/bash
# Two and three GPU searches at once, each a process of its own, as bots that think at the same moment.
#   run.sh CRATES_FOLDER(field-marshal of the checkout) NETS_FOLDER OUT_FOLDER [MOVES A CASE, 20] [ROOM, 800000]
# Needs the branch claude/project-thread-xg7ap1 from the commit in README.txt on. Three parts:
#   same-0, same-12   everybody's moves and waits begin at the same moments (450 ms and 100 ms); hand-overs one by one,
#                     then 12 written down ahead: about 9 minutes each
#   turns             450 ms and 450 ms, the searches a third of that apart, so that moves fall into others' waits: with and
#                     without holding back for who is on the clock; about 8 minutes
# PARTS="turns" for one of them; GPUSEARCH_HOLD=1x1024,2x512 (batches out x lines waiting: while it waits, while less hangs on
# its move; 1x512,2x1024) for another way to hold back. Takes the GPU, 3 to 6 cores, and up to 5 GB. The searches run at the live bots' priority.
# Send back everything in OUT_FOLDER; the tables are in OUT_FOLDER/table.txt.
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$1"; nets=$2; out=$3; moves=${4:-20}; room=${5:-800000}
mkdir -p "$out"
[ "${BUILT:-0}" = 1 ] || cargo build --release -p victris-gpusearch --example speed 2> "$out/build.txt"
speed=${SPEED:-target/release/examples/speed}
# the cases by columns: what search A, B and C do in each; "-" sits out
W=${WAY:-2k0w2048n512t8h128}; F=${W#*w2048}
same="
$W         -          -
$W         $W         -
$W         $W         $W
2k0w1024$F 2k0w1024$F 2k0w1024$F
1k0w2048$F 1k0w2048$F 1k0w2048$F
$W         1k0w1024$F -
$W         2k0w512$F  -
$W         1k0w512$F  -
$W         1k0w256$F  -
$W         2k0w1024$F -
$W         1k0w512$F  1k0w512$F
3w1024     $W         -
3w1024     3w1024     -
$W         -          -
"
# s1: holds back while it waits and another is on the clock; p: what hangs on its moves (40 more go first)
turns="
$W         -          -
$W         $W         -
${W}s1     ${W}s1     -
$W         $W         $W
${W}s1     ${W}s1     ${W}s1
${W}s1p150 ${W}s1p50  ${W}s1p50
$W         -          -
"
column() { echo "$1" | awk -v c="$2" 'NF { printf "%s%s", (n++ ? "," : ""), $c }'; }
pids=
trap 'for p in $pids; do kill $p 2>/dev/null || true; done' EXIT
# part NAME HAND_OVERS_AHEAD MS_WAITING MS_APART CASES
part() {
    local name=$1 from i=0 s
    # (time to open the stores and play the games beforehand)
    from=$(( $(date +%s) + ${LEAD:-25} ))
    { date; uptime; sysctl -n machdep.cpu.brand_string 2>/dev/null || true; } > "$out/$name-when.txt"
    pids=
    for s in A B C; do
        column "$5" $((i + 1)) > "$out/$name-$s-ways.txt"
        GPUSEARCH_BUSY=1 GPUSEARCH_AHEAD=$2 GPUSEARCH_FROM=$from GPUSEARCH_SHIFT=$(($4 * i)) GPUSEARCH_TURNS="$out/turns.map" \
            "$speed" "$nets" 450 "$3" "$room" "$moves" "$(cat "$out/$name-$s-ways.txt")" > "$out/$name-$s.txt" 2>&1 &
        pids="$pids $!"; i=$((i + 1))
    done
    for p in $pids; do wait $p; done
    pids=
    uptime >> "$out/$name-when.txt"
    python3 -I "$here/total.py" "$out" "$name" | tee -a "$out/table.txt"
}
for p in ${PARTS:-same-0 same-12 turns}; do
    case $p in
        same-*) part "$p" "${p#same-}" 100 0 "${CASES:-$same}" ;;
        turns) part turns "${ARMED:-0}" 450 300 "${CASES:-$turns}" ;;
    esac
done
