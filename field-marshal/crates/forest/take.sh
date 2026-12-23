#!/bin/bash
# take.sh [ONCE]: the M1 Max's lesson games go where the loop reads them. They come as /mnt/project-files/gpu-MAP-TIME.txz (its thread can only write there), a
# tar of nNNNN/w90-ID.own and .txt with leak.txt, what ownleak said of them on the Mac. A file that is not whole yet stays for the next time; one that is taken
# is deleted. Games go to isolation/gpu-first/ until isolation/MAP/gpu-ok exists (the training thread writes that once it has compared them), then to
# MAP/lessons/nNNNN/: the .own first, each under another name until it is whole, then the .txt.
S=/mnt/project-files; K=$S/isolation
# Where MAP/steady.txt is 100, games of the other kind (a line says "steady -") are left out: the first Mac played half of its games so by a wrong setting
steady() {
    [ "$(cat "$K/$2/steady.txt" 2>/dev/null)" = 100 ] || return
    python3 -I - "$1" "$2" <<'PY'
import glob, os, sys
at, mark = sys.argv[1], b"OWN1" + bytes([len(sys.argv[2])]) + sys.argv[2].encode()
for f in glob.glob(at + "/n*/w*.own"):
    txt = f[:-4] + ".txt"
    lines, games = open(txt).readlines(), open(f, "rb").read().split(mark)[1:]
    if len(lines) != len(games):
        print(os.path.basename(f), "left out:", len(games), "games,", len(lines), "lines")
        lines = games = []
    keep = [(g, l) for g, l in zip(games, lines) if " steady - " not in l]
    if len(keep) < len(lines): print(os.path.basename(f), len(lines) - len(keep), "of", len(lines), "left out")
    if not keep:
        os.remove(f); os.remove(txt)
        continue
    open(f, "wb").write(b"".join(mark + g for g, _ in keep))
    open(txt, "w").writelines(l for _, l in keep)
PY
}
take() {
    local p map t to d f n
    for p in "$S"/gpu-*-21-*.txz; do
        [ -s "$p" ] || continue
        map=$(basename "$p"); map=${map#gpu-}; map=${map%-*}; [ -d "$K/$map/nets" ] || continue
        t=$(mktemp -d); if ! tar xJf "$p" -C "$t" 2>/dev/null; then rm -rf "$t"; continue; fi
        steady "$t" "$map"
        [ -e "$K/$map/gpu-ok" ] && to=$K/$map/lessons || to=$K/gpu-first/$map
        n=0; ok=1
        for f in $(cd "$t" && ls -d n[0-9][0-9][0-9][0-9]/w*.own 2>/dev/null); do
            d=$to/$(dirname "$f"); mkdir -p "$d"
            for x in "$f" "${f%.own}.txt"; do cp "$t/$x" "$to/$x.part" && cmp -s "$t/$x" "$to/$x.part" && mv "$to/$x.part" "$to/$x" || { rm -f "$to/$x.part"; ok=0; }; done
            n=$((n + $(wc -l < "$t/${f%.own}.txt")))
        done
        [ $ok = 1 ] && rm -f "$p"
        echo "$(date -u +%H:%M:%SZ) $(basename "$p"): $n games to $to$([ $ok = 1 ] || echo ', NOT all, again next time')"
        rm -rf "$t"
    done
}
if [ -n "$1" ]; then take; else while :; do take; sleep 20; done; fi
