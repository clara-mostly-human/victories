#!/bin/bash
# take.sh [ONCE]: the M1 Max's lesson games go where the loop reads them. They come as /mnt/project-files/gpu-MAP-TIME.txz (its thread can only write there), a
# tar of nNNNN/w90-ID.own and .txt with leak.txt, what ownleak said of them on the Mac. A file that is not whole yet stays for the next time; one that is taken
# is deleted. Games go to isolation/gpu-first/ until isolation/MAP/gpu-ok exists (the training thread writes that once it has compared them), then to
# MAP/lessons/nNNNN/: the .own first, each under another name until it is whole, then the .txt.
S=/mnt/project-files; K=$S/isolation
take() {
    local p map t to d f n
    for p in "$S"/gpu-*-21-*.txz; do
        [ -s "$p" ] || continue
        map=$(basename "$p"); map=${map#gpu-}; map=${map%-*}; [ -d "$K/$map/nets" ] || continue
        t=$(mktemp -d); if ! tar xJf "$p" -C "$t" 2>/dev/null; then rm -rf "$t"; continue; fi
        [ -e "$K/$map/gpu-ok" ] && to=$K/$map/lessons || to=$K/gpu-first/$map
        n=0; ok=1
        for f in $(cd "$t" && ls -d n[0-9][0-9][0-9][0-9]/w*.own); do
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
