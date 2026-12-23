#!/bin/bash
# Lesson games on this Mac's GPU, for hours, beside other work.
#   ./run.sh          starts, or says that it runs already; returns at once
#   ./run.sh status   what it does now, games made and waiting to be sent
#   ./run.sh pause    leaves the GPU and the cores to others, within a second; nothing is lost, its memory stays taken
#   ./run.sh go       goes on after a pause
#   ./run.sh stop     ends and gives the memory back: all games that are over are packed, those under way go on at the next start
#   ./run.sh build    builds (once, and after a new package)
# map, worker   files: which map it plays (pillars-21 when there is none) and its number for the training (90)
# in/   put here: a newer network as MAP-n0211.json (or .json.gz); a setting as MAP-NAME (pillars-21-habit.txt). It is taken within seconds.
# out/  fetch from here and delete: gpu-MAP-TIME.txz, the games as `take.sh` on the training's side wants them. A name with .part is not finished.
# run/logs/ has the program's log of every start (the newest 50). When the program ends by itself (memory, a crash) the games under way are not lost either.
# Without a newer network it plays on with the one it has. Sizes: STORE, LIMIT (GB: it ends itself there), GAMES, SLICE.
# When macOS is short of memory it waits, ends itself if that lasts 3 seconds or gets worse, and starts again 90 seconds later.
cd "$(dirname "$0")" || exit 1
# (which map this Mac plays and its number among the training's machines stand in the files `map` and `worker`, once)
H=$PWD; map=${MAP:-$(cat map 2>/dev/null || echo pillars-21)}; worker=${WORKER:-$(cat worker 2>/dev/null || echo 90)}; R=$H/root/$map; bin=$H/field-marshal/target/release
gb=$(( $(sysctl -n hw.memsize 2>/dev/null || echo 34359738368) / 1073741824 ))
if [ $gb -ge 60 ]; then store=12; elif [ $gb -ge 30 ]; then store=3.5; else store=2; fi; store=${STORE:-$store}; limit=${LIMIT:-$(( gb >= 60 ? 24 : gb >= 30 ? 7 : 5 ))}; games=${GAMES:-$(( gb >= 60 ? 768 : gb >= 30 ? 256 : 160 ))}
slice=${SLICE:-$(cat slice 2>/dev/null || echo 8)}   # lines of one tree in a wave (8, 16 or 32); the file `slice` keeps it
every=${EVERY:-420}   # seconds between two packages, at least
mkdir -p in out held run/logs "$R/nets" "$R/lessons"
now() { date -u +%H:%M:%SZ; }
say() { echo "$(now) $*" >> run/log; }
alive() { [ -s "run/$1" ] && kill -0 "$(cat "run/$1")" 2>/dev/null; }
# what came in goes to its place
take_in() {
    local f n
    for f in in/$map-*; do
        [ -f "$f" ] || continue
        case $f in *.part|*.tmp) continue ;; esac
        # (not one that is still being written)
        [ "$(wc -c < "$f")" = "$(sleep 2; wc -c < "$f")" ] || continue
        n=${f#in/$map-}
        case $n in
        *.gz) gunzip -c "$f" > run/new && n=${n%.gz} || { say "$f does not unpack"; mv "$f" held/; continue; } ;;
        *) cp "$f" run/new ;;
        esac
        case $n in n[0-9]*.json) mv run/new "$R/nets/$n" ;; *) mv run/new "$R/$n" ;; esac
        rm -f "$f"; say "took $n"
    done
    # (the newest eight networks stay: games that a stop met go on with theirs)
    ls "$R/nets" | grep '^n[0-9]*\.json$' | sort -r | tail -n +9 | while read -r n; do rm -f "$R/nets/$n"; done
}
# all games that are written go into one file. The leak check runs first: a sign of a leak keeps them here
pack() {
    local own have t name
    own=$(cd "$R/lessons" && for f in n*/*.own; do [ -s "$f" ] && [ -s "${f%.own}.txt" ] && echo "$f"; done)
    [ -n "$own" ] || return
    have=$(cd "$R/lessons" && for f in $own; do cat "${f%.own}.txt"; done | wc -l | tr -d ' ')
    [ "$1" = all ] || [ "$have" -ge "${LEAST:-100}" ] || return
    name=gpu-$map-$(date -u +%Y%m%dT%H%M%SZ).txz; t=run/pack; rm -rf $t; mkdir $t
    (cd "$R/lessons" && "$bin/ownleak" "$map" $own) > $t/leak.txt 2>&1
    if grep "^LEAK?" $t/leak.txt | grep -qv "right too often"; then
        mkdir -p "held/$name.d"; cp $t/leak.txt "held/$name.d/"
        for f in $own; do mkdir -p "held/$name.d/$(dirname "$f")"; mv "$R/lessons/$f" "$R/lessons/${f%.own}.txt" "held/$name.d/$(dirname "$f")/"; done
        say "LEAK? $have games are held back in held/$name.d: $(grep '^LEAK?' $t/leak.txt | head -2 | tr '\n' ' ')"; return
    fi
    cp $t/leak.txt "$R/lessons/leak.txt"
    if (cd "$R/lessons" && tar cJf "$H/out/$name.part" leak.txt $(for f in $own; do echo "$f ${f%.own}.txt"; done)) && [ "$(tar tJf "out/$name.part" | wc -l)" -gt 2 ]; then
        mv "out/$name.part" "out/$name"
        (cd "$R/lessons" && for f in $own; do rm -f "$f" "${f%.own}.txt"; done; find . -type d -empty -name 'n*' -mmin +60 -delete)
        echo "$(date +%s) $have" >> run/packed; say "$have games in out/$name, $(( $(wc -c < "out/$name") / 1000 )) KB"
    else say "NOT packed: $have games stay for the next time"; rm -f "out/$name.part"; fi
}
main() {
    echo $$ > run/main; local last=0 p= code wait_=0 log
    trap 'rm -f run/main' EXIT
    say "begins: $map as machine $worker, $games games at once, $slice lines at a time in a tree, store $store GB, limit $limit GB"
    while [ ! -e run/stop ]; do
        take_in
        if ! alive game && [ "$(date +%s)" -ge $wait_ ]; then
            if [ -n "$p" ]; then
                wait "$p"; code=$?; p=; say "the program ended ($code): $(grep -v '^forest' run/game.log | tail -1 | cut -c1-200)"
                # (short of memory: others need it now)
                wait_=$(( $(date +%s) + (code == 3 ? 90 : code == 0 ? 0 : 30) ))
                rm -f run/game; continue
            fi
            # (a program that was killed leaves its copies of the store and the networks)
            rm -rf "$H/run/tmp" run/stopgame; mkdir -p "$H/run/tmp"
            log=$(date -u +%Y%m%dT%H%M%SZ).log; : > "run/logs/$log"; rm -f run/game.log; ln -s "logs/$log" run/game.log
            OWNPLAY_STOP=$H/run/stopgame TMPDIR=$H/run/tmp nice -n 5 "$bin/ownplay" "$map" "$R" "$worker" "$games" --forest "$store,$slice" --memory "$limit" --say 60 $MORE > run/game.txt 2> "run/logs/$log" & p=$!
            ls -t run/logs | tail -n +51 | while read -r n; do rm -f "run/logs/$n"; done
            echo $p > run/game; say "the program runs, process $p"
        fi
        if [ $(( $(date +%s) - last )) -ge "$every" ]; then pack; last=$(date +%s); fi
        sleep 5
    done
    if [ -n "$p" ]; then
        kill -CONT "$p" 2>/dev/null; echo now > run/stopgame
        for i in $(seq 40); do kill -0 "$p" 2>/dev/null || break; sleep 1; done; kill "$p" 2>/dev/null
    fi
    pack all; rm -f run/game run/stop run/stopgame; say stopped
}
case ${1:-start} in
main) main ;;
build)
    (cd field-marshal && cargo build --release -p marshal --bin ownplay && cargo build --release -p victris-engine --bin ownleak) > run/build.log 2>&1
    grep -E "^error|GPU|Finished" run/build.log; ls -l "$bin/ownplay" "$bin/ownleak" ;;
start)
    alive main && { echo "it runs already"; exit 0; }
    [ -x "$bin/ownplay" ] && [ -x "$bin/ownleak" ] || { echo "first: ./run.sh build"; exit 1; }
    ls "$R/nets" | grep -q '^n[0-9]*\.json$' || ls in/$map-n*.json* > /dev/null 2>&1 || { echo "no network in $R/nets or in/"; exit 1; }
    [ -s root/store/solved.store ] || { echo "root/store/solved.store is missing: the games would lack the solved positions"; exit 1; }
    rm -f run/stop; awake=$(command -v caffeinate); nohup ${awake:+$awake -i} /bin/bash "$H/run.sh" main > run/err 2>&1 < /dev/null &
    sleep 2; alive main && echo "started" || { echo "did not start:"; cat run/err; } ;;
pause) alive game && kill -STOP "$(cat run/game)" && say "paused" && echo paused ;;
go) alive game && kill -CONT "$(cat run/game)" && say "goes on" && echo "goes on" ;;
stop) touch run/stop; for i in $(seq 90); do alive main || break; sleep 1; done; tail -3 run/log ;;
status)
    alive main && echo "runs" || echo "does NOT run"
    tail -5 run/log; grep "^forest" run/game.log 2>/dev/null | tail -1
    awk -v t="$(date +%s)" '{n += $2; if ($1 > t - 3600) h += $2} END {print n + 0, "games packed so far,", h + 0, "of them in the last hour"}' run/packed 2>/dev/null
    echo "in out/: $(ls out | grep -c 'txz$') files, $(du -sh out | cut -f1)"; ls "$R/nets" | tail -1 ;;
*) sed -n 2,12p "$0" ;;
esac
