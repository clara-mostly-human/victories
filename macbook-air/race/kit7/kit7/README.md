# The 7-tick fill on more machines

15,160 positions, 5 ticks before our costliest hits against songbird, the costliest first, on the three maps. Each gets the best
play for both sides 7 ticks deep, at most 150 s a position. Solver: grow3 eb249cf93.

    mkdir -p ~/seven && tar xzf /mnt/project-files/solver-race/costly/seven/kit7.tar.gz -C ~/seven && cd ~/seven/kit7
    nohup ./run.sh PART PARTS > run.log 2>&1 &          # PART counts from 0; every machine the same PARTS
    python3 count.py                                    # how far all machines together are

- One process a core, about 1 GB each. Answers land in /mnt/project-files/solver-race/costly/seven/cloud, eight positions a file.
- Stopped or restarted: the same command goes on where it was.
- A cloud machine stops its jobs a few minutes after the thread's turn ends, so look in on it (sleep 50, count.py) until it is done.
- About 1.2 core minutes a position: 300 core hours in all, so 20 machines of 4 cores need about 4 hours, and the first hour has the
  costliest quarter.
- `./grow3: Illegal instruction`: the machine has an older processor than the one it was built on. Say so in the thread "Find how to
  beat songbird", do not go on.
