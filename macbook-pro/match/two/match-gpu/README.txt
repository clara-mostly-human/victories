Two searches against each other in whole games with no clock, their networks on this Mac's GPU. Needs macOS 26 and Rust.

  ./build.sh                                      (needs the network once, for the package serde_json)
  ./matchgpu MAP A.json B.json FIRST PAIRS THREADS A_SETTING B_SETTING OUT.jsonl
  python3 matchsum.py OUT.jsonl [more OUT files]  score of A with its 95% margin, at any time

MAP          arena-21, columns-21 or pillars-21
FIRST PAIRS  start number N is always the same start with the same draws, the same as in matchcpu. Each is played twice, seats
             swapped, and the OUT files of several machines are added up by matchsum.py. Run again with the same OUT it goes on
             where it stopped.
THREADS      games at once, one a fast core, all on one GPU. About 1.8 GB a thread.
SETTING      LINES:WAY. LINES: new lines a move, on top of what stays of the tree. WAY: how many batches are out at once, then
             letters with a number each: w lines waiting (2048), f least positions of a batch (1), t lines that go down together
             (0), a how often a stopped line goes on (0), g how fast the weight of the shares grows with the lines (0),
             c that weight (the bots'), k pairs worked out ahead (1), x lines a position must expect for that (0),
             j all ways to a position share it (0 no, 1 yes, 2 and hand on the average of all its lines),
             d lines on their way down at once (6), r room in the store in positions (500000, as the live bots have).
             LINES:cpu is the processor's search, one line at a time, as matchcpu has it.
Both sides see where both fighters are. Shots round corners and led shots on the maps with walls, as live (LIVE=0: without).

Examples, at the live bots' size:
  growing exploration   ./matchgpu arena-21 N.json N.json 0 100 4 142000:2w2048f512g0.3 142000:2w2048f512 grow.jsonl
  two networks          ./matchgpu columns-21 mix.json start.json 0 100 4 142000:2w2048f512 142000:2w2048f512 mix.jsonl
  groups                ./matchgpu arena-21 N.json N.json 0 100 4 142000:2w2048f512t16 142000:2w2048f512 groups.jsonl
  joined tree           ./matchgpu columns-21 N.json N.json 0 100 4 142000:2w2048f512j1 142000:2w2048f512 joined.jsonl

How fast is it here?  STOP_AFTER=60 ./matchgpu arena-21 N.json N.json 0 50 4 142000:2w2048f512 142000:2w2048f512 speed.jsonl
             says how many lines a second in all and how much of the time the cores wait for the GPU. Try 2, 4, 6 and 8 threads,
             f512 and f768, and GPUSEARCH_SIDE=1 in the environment (batches side by side on the GPU).
How far apart are two settings?  ALIKE=1 STOP_AFTER=60 ./matchgpu ... : A plays both seats, B searches the same positions; the end
             says which part of B's lines went elsewhere at the root and how often B would have played another turn.
