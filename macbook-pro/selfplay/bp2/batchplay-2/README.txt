Replaces batchplay in gpu-selfplay-m1max (and src/play/src/main.rs in its source). Same games, same files.
The old one let macOS keep memory the search trees had already freed: 5 GB in use for 0.6 GB of live data on
the Air, rising and falling in waves. This one uses freed memory again itself. On the Air 160 games now stay
at 1.2 GB and 240 games at about 1.9 GB, flat.
MEM=12 before the command: above 12 GB it starts no new games until enough have ended (nothing is lost).
Each line of lessons.log now begins with the memory in use.
  MEM=12 nohup caffeinate -is ./batchplay lessons columns-21 nets/x2.json lessons3 8 768 3200 3000000 6 > lessons3.log 2>&1 &
