Lessons on the processor: a network plays itself, both sides seeing everything, 3,200 lines a position, one game a thread.
Needs Rust; ./build.sh once (serde_json comes over the network). About 40 s a game a thread.

  ./build.sh
  nohup ./lessonscpu MAP nets/NET.json OUTDIR THREADS 3200 FIRST_ID HOURS > OUTDIR.txt 2>&1 &

THREADS: all the machine's. FIRST_ID: another for each machine, so no two play the same games:
  pillars-21  nets/pillars-start.json   machine 1: 20000000   machine 2: 21000000   machine 3: 22000000   machine 4: 23000000
  arena-21    nets/arena-start.json     machine 1: 30000000   machine 2: 31000000   machine 3: 32000000   machine 4: 33000000
Games are added to OUTDIR/gNNNN.az as they end, 250 games a file (about 7 MB). Copy OUTDIR to the shared folder as
lessons/MAP/FIRST_ID/ every 15 minutes: finished files once, the newest one again each time.
Started again with the same FIRST_ID and OUTDIR it goes on after the games it has. touch OUTDIR/stop ends it.
LIVE=1 in front adds the live bots' shots round corners, off one wall and led: leave it out for now.
