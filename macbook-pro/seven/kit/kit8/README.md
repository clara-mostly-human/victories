# The 7-tick fill, shared by any number of machines

Positions 5 ticks before our costliest hits against songbird (15,160 in all), each solved for both sides 7 ticks deep.

    mkdir -p ~/seven && tar xzf /mnt/project-files/solver-race/costly/seven/fill-kit.tar.gz -C ~/seven && cd ~/seven/kit8
    nohup ./fill.sh MACHINE 16 > fill.log 2>&1 &       # MACHINE: this machine's number, 0 to 15
    python3 count.py                                   # how far all machines together are

- Round 1 gives a position 20 seconds: that solves the most positions a minute. What it leaves gets longer in the next lists.
- The jobs are lists in ../jobs (round1.list, round2.list ...). When a list is done the script waits for the next one, so leave it running.
- A newer solver is taken over from ../jobs by itself. Nobody has to restart anything.
- Answers land in ../cloud, up to eight positions a file. One process a core, about 1 GB each.
- A cloud machine stops its jobs a few minutes after the thread's turn ends, so keep looking in on it (sleep 50, count.py).
- `Illegal instruction` in work/*.err: this processor is older than the one the solver was built on. Say so in the thread
  "Find how to beat songbird" and stop.
